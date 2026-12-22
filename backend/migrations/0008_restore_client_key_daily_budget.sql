-- 0007 已删除原日上限。无法推断用户原配置，恢复后默认不限额。
ALTER TABLE client_api_keys
    ADD COLUMN daily_limit_usd numeric(20,10) NOT NULL DEFAULT 0 CHECK (daily_limit_usd >= 0);

ALTER TABLE client_api_key_budget_windows
    ADD COLUMN daily_start timestamptz,
    ADD COLUMN daily_end timestamptz,
    ADD COLUMN daily_used_usd numeric(20,10) NOT NULL DEFAULT 0 CHECK (daily_used_usd >= 0),
    ADD CONSTRAINT daily_window_order CHECK (
        (daily_start IS NULL AND daily_end IS NULL) OR
        (daily_start IS NOT NULL AND daily_end IS NOT NULL AND daily_start <= daily_end)
    );

-- 只回填本部署自然日内有结算事件的密钥。业务备份缺少之前的逐笔费用，
-- 不用请求统计或外部汇总补造账本，也不改写历史快照。
WITH bounds AS (
    SELECT current_setting('muxrelay.day_start', true)::timestamptz AS day_start,
           current_setting('muxrelay.day_end', true)::timestamptz AS day_end
), charges AS (
    SELECT e.client_api_key_id, sum(e.amount_usd) AS used
    FROM client_api_key_charge_events e CROSS JOIN bounds b
    WHERE e.completed_at >= b.day_start AND e.completed_at < b.day_end
    GROUP BY e.client_api_key_id
)
UPDATE client_api_key_budget_windows w
SET daily_start = b.day_start, daily_end = b.day_end, daily_used_usd = c.used
FROM charges c CROSS JOIN bounds b
WHERE w.client_api_key_id = c.client_api_key_id;

-- 0007 只回填了累计用量。以该迁移的事务时间划分新旧费用，只补当时有效的
-- 7 日窗口在升级前的部分。手动重置和自然换期均不能重新扣入旧费用。
WITH first_period AS (
    SELECT w.client_api_key_id, w.weekly_start, w.weekly_end, w.weekly_used_usd,
           w.thirty_day_used_usd, w.revision, w.charge_history_since, m.installed_on AS cutover
    FROM client_api_key_budget_windows w
    JOIN client_api_keys k ON k.id = w.client_api_key_id
    JOIN _sqlx_migrations m ON m.version = 7 AND m.success
    WHERE k.created_at < m.installed_on
      AND w.thirty_day_reset_at IS NULL
      AND (w.thirty_day_start IS NULL OR (
          w.thirty_day_start >= m.installed_on
          AND w.thirty_day_start < m.installed_on + interval '720 hours'
          AND w.thirty_day_end > now()
      ))
), carry AS (
    -- 升级时的周窗口仍在。由周账本扣除升级后已结算的重叠部分，
    -- 也适用于升级前从业务备份恢复、只剩周用量的密钥。
    SELECT p.client_api_key_id, p.weekly_used_usd -
        CASE WHEN p.charge_history_since > p.cutover THEN
            -- 升级后恢复的备份缺少逐笔记录，只有周窗口覆盖整个首期至今
            -- 才能确定首期已用金额全部包含在周用量内。
            CASE WHEN p.weekly_end > now() THEN p.thirty_day_used_usd END
        ELSE (
            SELECT coalesce(sum(e.amount_usd), 0)
            FROM client_api_key_charge_events e
            WHERE e.client_api_key_id = p.client_api_key_id
              AND e.completed_at >= p.cutover AND e.completed_at < p.weekly_end
        ) END AS missing
    FROM first_period p
    WHERE p.weekly_start < p.cutover AND p.cutover < p.weekly_end
      AND p.weekly_used_usd > 0

    UNION ALL

    -- 周窗口已换期时，只用实际准入快照定位旧边界。费用仍取自逐笔账本。
    -- 若有手动改窗记录，升级前的快照可能已失效，只接受升级后的观测。
    SELECT p.client_api_key_id, (
        SELECT sum(e.amount_usd)
        FROM client_api_key_charge_events e
        WHERE e.client_api_key_id = p.client_api_key_id
          AND e.completed_at >= old_week.starts_at AND e.completed_at < p.cutover
    )
    FROM first_period p
    CROSS JOIN LATERAL (
        SELECT bounds.starts_at
        FROM model_requests r
        CROSS JOIN LATERAL (
            SELECT r.execution_context_json #> '{admission,budget,weekly}' AS week
        ) snapshot
        CROSS JOIN LATERAL (
            SELECT CASE WHEN pg_input_is_valid(week->>'windowStart', 'timestamptz')
                        THEN (week->>'windowStart')::timestamptz END AS starts_at,
                   CASE WHEN pg_input_is_valid(week->>'windowEnd', 'timestamptz')
                        THEN (week->>'windowEnd')::timestamptz END AS ends_at
        ) bounds
        WHERE r.client_api_key_ref = p.client_api_key_id
          AND r.started_at < p.weekly_start
          AND (p.revision = 0 OR r.started_at >= p.cutover)
          AND bounds.starts_at < p.cutover AND p.cutover < bounds.ends_at
        ORDER BY r.started_at DESC, r.id DESC
        LIMIT 1
    ) old_week
    WHERE p.weekly_start >= p.cutover
      AND (p.charge_history_since IS NULL OR p.charge_history_since <= old_week.starts_at)
)
UPDATE client_api_key_budget_windows w
-- 只结转用量，不启用上限，也不创建或移动 30 日窗口。
SET thirty_day_used_usd = w.thirty_day_used_usd + c.missing
FROM carry c
WHERE w.client_api_key_id = c.client_api_key_id AND c.missing > 0;
