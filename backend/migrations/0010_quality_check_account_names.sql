-- 与新检测保存名称时的 Rust str::trim 一致，显式列出 Unicode 空白以免依赖数据库区域设置。
WITH whitespace(chars) AS (
    VALUES (U&'\0009\000A\000B\000C\000D\0020\0085\00A0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200A\2028\2029\202F\205F\3000')
), names AS (
    SELECT a.id, a.provider_kind, a.created_at,
           COALESCE(NULLIF(btrim(a.name, w.chars), ''),
                    NULLIF(btrim(split_part(a.email, '@', 1), w.chars), '')) AS label
    FROM provider_accounts AS a CROSS JOIN whitespace AS w
)
UPDATE quality_check_runs AS r
SET summary = jsonb_set(r.summary, '{accountName}', to_jsonb(n.label))
FROM names AS n CROSS JOIN whitespace AS w
WHERE r.account_id = n.id
  AND r.summary->>'accountId' = n.id
  AND r.summary->>'provider' = n.provider_kind
  -- 删除后重建的同号账号不能为更早的检测提供名称。
  AND n.created_at <= r.created_at
  AND n.label IS NOT NULL
  AND NULLIF(btrim(r.summary->>'accountName', w.chars), '') IS NULL;
