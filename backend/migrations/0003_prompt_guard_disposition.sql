-- 人工核查与审查原始结论分开保存，后续被锁请求关联首次触发事件。
ALTER TABLE prompt_guard_incidents
    ADD COLUMN parent_request_id text,
    ADD COLUMN lock_scope text CHECK (lock_scope IN ('session', 'prompt', 'session_and_prompt')),
    ADD COLUMN lock_expires_at timestamptz,
    ADD COLUMN released_at timestamptz;

UPDATE prompt_guard_incidents i SET
    lock_scope = l.scope,
    lock_expires_at = l.expires_at
FROM (SELECT request_id, CASE WHEN bool_or(scope LIKE 'session:%') AND bool_or(scope LIKE 'prompt:%') THEN 'session_and_prompt'
             WHEN bool_or(scope LIKE 'session:%') THEN 'session' ELSE 'prompt' END AS scope,
             max(expires_at) AS expires_at FROM prompt_guard_locks GROUP BY request_id) l
WHERE i.request_id = l.request_id;

CREATE INDEX prompt_guard_locks_event ON prompt_guard_locks(request_id, client_key_id, protocol, expires_at);
CREATE INDEX prompt_guard_incidents_parent ON prompt_guard_incidents(parent_request_id) WHERE parent_request_id IS NOT NULL;

CREATE TABLE prompt_guard_dispositions (
    -- 请求保留期可以短于限制有效期，触发请求被清理后仍须支持解除并留痕。
    request_id text PRIMARY KEY,
    revision bigint NOT NULL CHECK (revision > 0),
    status text NOT NULL CHECK (status IN ('pending', 'processed')),
    conclusion text NOT NULL CHECK (conclusion IN ('keep', 'release', 'resolve', 'reopen')),
    reason text NOT NULL CHECK (char_length(reason) <= 1000),
    actor text NOT NULL,
    handled_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE prompt_guard_disposition_history (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id text NOT NULL REFERENCES prompt_guard_dispositions(request_id) ON DELETE CASCADE,
    revision bigint NOT NULL,
    conclusion text NOT NULL,
    reason text NOT NULL,
    actor text NOT NULL,
    handled_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (request_id, revision)
);

-- 当前限制实时读取锁表，不能把请求时的 lockApplied 当成现在仍在生效。
CREATE VIEW prompt_guard_record_workflow AS
SELECT o.*, e.request_id AS guard_event_id,
    e.request_id = o.id AND risk.required AS guard_needs_review,
    CASE WHEN risk.required THEN coalesce(d.status, 'pending') ELSE 'not_required' END AS guard_processing_status,
    coalesce(d.revision, 0) AS guard_review_revision,
    active.id IS NOT NULL AS guard_restricted,
    jsonb_build_object(
        'eventRequestId', e.request_id,
        'needsReview', risk.required,
        'status', CASE WHEN risk.required THEN coalesce(d.status, 'pending') ELSE 'not_required' END,
        'revision', coalesce(d.revision, 0),
        -- 只统计请求仍保留的后续被锁请求，使用父事件索引，不受证据清理批次差异影响。
        'followupCount', followup.count,
        'conclusion', d.conclusion, 'reason', d.reason, 'actor', d.actor, 'handledAt', d.handled_at,
        'restriction', CASE WHEN origin.lock_expires_at IS NOT NULL THEN jsonb_build_object(
            'status', CASE WHEN active.id IS NOT NULL THEN 'active' WHEN origin.released_at IS NOT NULL THEN 'released'
                           WHEN origin.lock_expires_at <= now() THEN 'expired' ELSE 'superseded' END,
            'scope', coalesce(active.scope, origin.lock_scope), 'reasonCode', origin.code, 'lockedAt', origin.observed_at,
            'expiresAt', coalesce(active.expires_at, origin.lock_expires_at), 'lockId', active.id, 'revision', active.revision
        ) END
    ) AS guard_workflow
FROM model_request_observations o
LEFT JOIN prompt_guard_incidents i ON i.request_id = o.id
CROSS JOIN LATERAL (SELECT coalesce(i.parent_request_id, o.id) AS request_id) e
LEFT JOIN model_request_observations source ON source.id = e.request_id
LEFT JOIN prompt_guard_incidents origin ON origin.request_id = e.request_id
LEFT JOIN prompt_guard_dispositions d ON d.request_id = e.request_id
LEFT JOIN LATERAL (
    SELECT l.id, l.revision, l.expires_at,
        CASE WHEN bool_or(l.scope LIKE 'session:%') OVER () AND bool_or(l.scope LIKE 'prompt:%') OVER () THEN 'session_and_prompt'
             WHEN bool_or(l.scope LIKE 'session:%') OVER () THEN 'session' ELSE 'prompt' END AS scope
    FROM prompt_guard_locks l
    WHERE l.request_id = e.request_id AND l.client_key_id = o.client_api_key_ref
        AND l.protocol = o.protocol AND l.expires_at > now()
    ORDER BY l.expires_at DESC, l.id DESC LIMIT 1
) active ON true
-- 待办来自当前有效锁、明确策略拒绝或人工处置；普通告警、观察与系统故障仍留在日志。
CROSS JOIN LATERAL (SELECT active.id IS NOT NULL OR d.request_id IS NOT NULL
    OR coalesce(source.prompt_guard_summary->'upstreamPolicy'->>'code' IN ('cyber_policy', 'content_policy_violation'), false)
    AS required) risk
LEFT JOIN LATERAL (
    SELECT count(*) AS count FROM prompt_guard_incidents child WHERE child.parent_request_id = e.request_id
        AND EXISTS (SELECT 1 FROM model_requests retained WHERE retained.id = child.request_id)
) followup ON true;

-- 首字只保存实际正文观测；analytics 版本升级后由现有有界回填重建历史投影。
ALTER TABLE request_analytics_facts
    ADD COLUMN first_text_ms bigint CHECK (first_text_ms >= 0);
