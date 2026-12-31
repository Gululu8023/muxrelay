-- 只为新检测提供默认设置，不给历史计划补写未曾观测到的超时值。
ALTER TABLE runtime_settings
    ADD COLUMN quality_check_first_response_timeout_seconds bigint NOT NULL DEFAULT 600
        CHECK (quality_check_first_response_timeout_seconds BETWEEN 30 AND 3600),
    ADD COLUMN quality_check_idle_timeout_seconds bigint NOT NULL DEFAULT 600
        CHECK (quality_check_idle_timeout_seconds BETWEEN 30 AND 3600);
