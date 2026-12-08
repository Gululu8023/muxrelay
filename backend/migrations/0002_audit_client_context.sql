-- 旧 source_ip 保持连接对端语义，缺失的客户端来源和尝试用户名不回填。
ALTER TABLE admin_audit_events
    ADD COLUMN client_ip inet,
    ADD COLUMN ip_source text CHECK (ip_source IN ('peer', 'x-forwarded-for', 'x-real-ip', 'cf-connecting-ip')),
    ADD COLUMN attempted_username text;
