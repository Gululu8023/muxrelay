-- 审计对象在写入事务内保存当时的展示名称快照，供日志直接显示；此前的记录保持未知，不按当前状态补写。
ALTER TABLE admin_audit_events
    ADD COLUMN entity_label text CHECK (entity_label IS NULL OR char_length(entity_label) BETWEEN 1 AND 256);
