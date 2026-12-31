-- 检测记录按整批清理，账号移除不影响历史。独立于客户端调用、费用账本和账号调度。
CREATE TABLE quality_check_tasks (
    id text PRIMARY KEY,
    plan jsonb NOT NULL,
    status text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX quality_check_expiry ON quality_check_tasks(created_at) WHERE status <> 'running';

CREATE TABLE quality_check_runs (
    id text PRIMARY KEY,
    task_id text NOT NULL REFERENCES quality_check_tasks(id) ON DELETE CASCADE,
    account_id text NOT NULL,
    created_at timestamptz NOT NULL,
    status text NOT NULL,
    summary jsonb NOT NULL
);
CREATE INDEX quality_check_task_runs ON quality_check_runs(task_id);
CREATE INDEX quality_check_history ON quality_check_runs(account_id,created_at DESC);
CREATE INDEX quality_check_recent ON quality_check_runs(created_at DESC);
-- 同一账号跨批次可以排队，但同时只能执行一条检测。
CREATE UNIQUE INDEX quality_check_one_active ON quality_check_runs(account_id) WHERE status = 'running';

CREATE TABLE quality_check_items (
    run_id text NOT NULL REFERENCES quality_check_runs(id) ON DELETE CASCADE,
    ordinal integer NOT NULL,
    evidence jsonb NOT NULL,
    PRIMARY KEY(run_id,ordinal)
);
