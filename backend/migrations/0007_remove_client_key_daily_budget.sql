-- 7 日窗口和历史准入快照保持原样。30 日窗口在升级后的首次准入开启。
ALTER TABLE client_api_keys
    DROP COLUMN daily_limit_usd,
    ADD COLUMN thirty_day_limit_usd numeric(20,10) NOT NULL DEFAULT 0 CHECK (thirty_day_limit_usd >= 0),
    ADD COLUMN lifetime_limit_usd numeric(20,10) NOT NULL DEFAULT 0 CHECK (lifetime_limit_usd >= 0);

ALTER TABLE client_api_key_budget_windows
    DROP COLUMN daily_start,
    DROP COLUMN daily_end,
    DROP COLUMN daily_used_usd,
    DROP COLUMN daily_explicit,
    ADD COLUMN thirty_day_start timestamptz,
    ADD COLUMN thirty_day_end timestamptz,
    ADD COLUMN thirty_day_reset_at timestamptz,
    ADD COLUMN thirty_day_used_usd numeric(20,10) NOT NULL DEFAULT 0 CHECK (thirty_day_used_usd >= 0),
    ADD COLUMN lifetime_start timestamptz,
    ADD COLUMN lifetime_used_usd numeric(20,10) NOT NULL DEFAULT 0 CHECK (lifetime_used_usd >= 0),
    ADD CONSTRAINT thirty_day_window_order CHECK (
        (thirty_day_start IS NULL AND thirty_day_end IS NULL) OR
        (thirty_day_start IS NOT NULL AND thirty_day_end IS NOT NULL
            AND thirty_day_end - thirty_day_start = interval '720 hours')
    );

-- 业务备份保留窗口但不含逐请求事件。费用历史断档的 Key 从本次升级开始累计。
-- 历史完整时仅在迁移中汇总一次。新 Key 未手动重置时沿用 Key 创建时间。
UPDATE client_api_key_budget_windows w
SET lifetime_start = CASE WHEN w.charge_history_since IS NULL THEN k.created_at ELSE now() END,
    lifetime_used_usd = CASE WHEN w.charge_history_since IS NULL THEN (
        SELECT coalesce(sum(e.amount_usd), 0)
        FROM client_api_key_charge_events e
        WHERE e.client_api_key_id = w.client_api_key_id
    ) ELSE 0 END
FROM client_api_keys k
WHERE k.id = w.client_api_key_id;
