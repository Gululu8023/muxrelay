-- 延续原有摘要校验，历史记录不要求补齐诊断字段。
CREATE OR REPLACE FUNCTION prompt_guard_assessment_valid(document jsonb) RETURNS boolean
    LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
    AS $$
declare
  spec record;
  item jsonb;
  member jsonb;
  field text;
begin
  if jsonb_typeof(document) is distinct from 'object'
     or not (document ?& array['policyVersion','rulesVersion','normalizationVersion','mode','action','wouldAction','rawScore','signalScore','auditScore','decisionScore','categories','hits','coverage','localMs','totalMs','evaluationCount','reuseCount'])
     or document - array['policyVersion','rulesVersion','normalizationVersion','mode','action','wouldAction','rawScore','signalScore','auditScore','decisionScore','categories','hits','omittedHits','coverage','coverageIssue','reasonCode','review','terminal','upstreamPolicy','localMs','totalMs','evaluationCount','reuseCount'] <> '{}'::jsonb then
    return false;
  end if;
  for spec in select * from (values
    ('policyVersion','string'), ('rulesVersion','string'), ('normalizationVersion','string'),
    ('mode','string'), ('action','string'), ('wouldAction','string'), ('coverage','string'),
    ('rawScore','number'), ('signalScore','number'), ('auditScore','number'), ('decisionScore','number'),
    ('localMs','number'), ('totalMs','number'), ('evaluationCount','number'), ('reuseCount','number'),
    ('categories','array'), ('hits','array')) as fields(name, kind) loop
    if jsonb_typeof(document -> spec.name) is distinct from spec.kind then return false; end if;
  end loop;
  if document ->> 'mode' not in ('enforce','observe','unknown')
     or document ->> 'action' not in ('disabled','allow','warn','block','coverage_error','unavailable','cancelled')
     or document ->> 'wouldAction' not in ('disabled','allow','warn','block','coverage_error','unavailable','cancelled')
     or document ->> 'coverage' not in ('complete','text_only','incomplete')
     or jsonb_array_length(document -> 'hits') > 1024 then return false; end if;
  for field in select unnest(array['rawScore','signalScore','auditScore','decisionScore','evaluationCount','reuseCount','omittedHits','localMs','totalMs']) loop
    item := document -> field;
    if item is null then continue; end if;
    if jsonb_typeof(item) <> 'number' or item #>> '{}' !~ '^[0-9]+$'
       or (item #>> '{}')::numeric > (case when field in ('localMs','totalMs') then 18446744073709551615 else 4294967295 end) then return false; end if;
  end loop;
  if document ? 'terminal' and jsonb_typeof(document -> 'terminal') <> 'boolean' then return false; end if;
  if document ? 'reasonCode' and jsonb_typeof(document -> 'reasonCode') not in ('string','null') then return false; end if;
  -- 设置不可读时没有本地判定。重试在新一轮设置读取完成前取消，会沿用上一次的未知模式。
  if document ->> 'mode' = 'unknown' then
    if not (document @> '{"coverage":"incomplete","rawScore":0,"signalScore":0,"auditScore":0,"decisionScore":0,"localMs":0}'::jsonb)
       or document -> 'categories' <> '[]'::jsonb or document -> 'hits' <> '[]'::jsonb
       or coalesce(document -> 'omittedHits', '0'::jsonb) <> '0'::jsonb
       or coalesce(document -> 'terminal', 'false'::jsonb) <> 'false'::jsonb
       or coalesce(document -> 'review', 'null'::jsonb) <> 'null'::jsonb
       or document ? 'coverageIssue'
       or (document -> 'upstreamPolicy' <> 'null'::jsonb
           and not (document -> 'upstreamPolicy' @> '{"recorded":false,"lockApplied":false}'::jsonb))
       or (document @> '{"action":"allow","wouldAction":"unavailable","reasonCode":"prompt_guard_settings_unavailable"}'::jsonb
           or (document @> '{"action":"cancelled","wouldAction":"cancelled"}'::jsonb
               and document ->> 'reasonCode' in ('prompt_guard_cancelled','prompt_guard_deadline'))) is not true then
      return false;
    end if;
  end if;
  -- 路径只允许协议字段和十进制下标。解码诊断引用原始文本段，不接收正文、动态键或块类型。
  if document ? 'coverageIssue' then
    member := document -> 'coverageIssue';
    if document ->> 'coverage' <> 'incomplete' or jsonb_typeof(member) <> 'object' then return false; end if;
    if member - array['kind','origin','source'] <> '{}'::jsonb
       or jsonb_typeof(member -> 'kind') is distinct from 'string'
       or jsonb_typeof(member -> 'origin') is distinct from 'string'
       or jsonb_typeof(member -> 'source') is distinct from 'string'
       or member ->> 'kind' not in ('unknown_extension','unknown_block','invalid_content','nesting_limit','decode_failed','decode_limit','decode_budget')
       or member ->> 'origin' not in ('current_user','history','system','instructions','developer','extension','tool_arguments','tool_output')
       or member ->> 'source' !~ '^(instructions|system|prompt|query|tools|output_config|response_format|text|extensions|(input|messages)(\[(0|[1-9][0-9]{0,19})\])?)(\.text\[(0|[1-9][0-9]{0,19})\])?$'
       or (member ->> 'kind' in ('decode_failed','decode_limit','decode_budget')) <> (member ->> 'source' ~ '\.text\[')
       or (member ->> 'kind' = 'unknown_extension' and (member ->> 'origin' <> 'extension' or member ->> 'source' <> 'extensions')) then
      return false;
    end if;
  end if;
  for member in select value from jsonb_array_elements(document -> 'categories') loop
    if jsonb_typeof(member) <> 'object'
       or not (member ?& array['category','rawScore','decisionScore','observationOnly'])
       or member - array['category','rawScore','decisionScore','observationOnly'] <> '{}'::jsonb
       or jsonb_typeof(member -> 'category') <> 'string'
       or jsonb_typeof(member -> 'observationOnly') <> 'boolean' then return false; end if;
    for field in select unnest(array['rawScore','decisionScore']) loop
      item := member -> field;
      if jsonb_typeof(item) <> 'number' or item #>> '{}' !~ '^[0-9]+$'
         or (item #>> '{}')::numeric > 4294967295 then return false; end if;
    end loop;
  end loop;
  for member in select value from jsonb_array_elements(document -> 'hits') loop
    if jsonb_typeof(member) <> 'object'
       or not (member ?& array['ruleId','category','origin','source','representation','weight','effectiveWeight','signalOnly','observationOnly'])
       or member - array['ruleId','category','origin','source','representation','weight','effectiveWeight','signalOnly','observationOnly'] <> '{}'::jsonb then return false; end if;
    for field in select unnest(array['ruleId','category','origin','source','representation']) loop
      if jsonb_typeof(member -> field) <> 'string' then return false; end if;
    end loop;
    for field in select unnest(array['signalOnly','observationOnly']) loop
      if jsonb_typeof(member -> field) <> 'boolean' then return false; end if;
    end loop;
    for field in select unnest(array['weight','effectiveWeight']) loop
      item := member -> field;
      if jsonb_typeof(item) <> 'number' or item #>> '{}' !~ '^[0-9]+$'
         or (item #>> '{}')::numeric > 4294967295 then return false; end if;
    end loop;
  end loop;
  member := document -> 'upstreamPolicy';
  if member is not null and member <> 'null'::jsonb then
    if jsonb_typeof(member) <> 'object'
       or not (member ?& array['code','recorded','lockApplied'])
       or member - array['code','recorded','lockApplied'] <> '{}'::jsonb
       or jsonb_typeof(member -> 'code') <> 'string'
       or member ->> 'code' not in ('cyber_policy','content_policy_violation','refusal')
       or jsonb_typeof(member -> 'recorded') <> 'boolean'
       or jsonb_typeof(member -> 'lockApplied') <> 'boolean' then return false; end if;
  end if;
  member := document -> 'review';
  if member is not null and member <> 'null'::jsonb then
    if jsonb_typeof(member) <> 'object'
       or not (member ?& array['result','thresholdBps','evaluatedCategories','inputChars','selectedBlocks','omittedBlocks','omittedChars','projection','redacted'])
       or member - array['result','confidenceBps','thresholdBps','evaluatedCategories','inputChars','selectedBlocks','omittedBlocks','omittedChars','projection','redacted','requestMode','categoryScores'] <> '{}'::jsonb then return false; end if;
    for field in select unnest(array['result','projection','requestMode']) loop
      if member ? field and jsonb_typeof(member -> field) <> 'string' then return false; end if;
    end loop;
    if jsonb_typeof(member -> 'redacted') <> 'boolean'
       or jsonb_typeof(member -> 'evaluatedCategories') <> 'array' then return false; end if;
    if exists(select 1 from jsonb_array_elements(member -> 'evaluatedCategories') value where jsonb_typeof(value) <> 'string') then return false; end if;
    for field in select unnest(array['confidenceBps','thresholdBps','inputChars','selectedBlocks','omittedBlocks','omittedChars']) loop
      item := member -> field;
      if field = 'confidenceBps' and (item is null or item = 'null'::jsonb) then continue; end if;
      if jsonb_typeof(item) <> 'number' or item #>> '{}' !~ '^[0-9]+$'
         or (item #>> '{}')::numeric > (case when field in ('confidenceBps','thresholdBps') then 10000 when field = 'omittedChars' then 18446744073709551615 else 4294967295 end) then return false; end if;
    end loop;
    item := member -> 'categoryScores';
    if item is not null then
      if jsonb_typeof(item) <> 'object' then return false; end if;
      for spec in select * from jsonb_each(item) loop
        if jsonb_typeof(spec.value) <> 'number' or spec.value #>> '{}' !~ '^[0-9]+$'
           or (spec.value #>> '{}')::numeric > 10000 then return false; end if;
      end loop;
    end if;
  end if;
  return true;
exception when invalid_text_representation or numeric_value_out_of_range then
  return false;
end;
$$;

-- 当前限制实时读取锁表，不能把请求时的 lockApplied 当成现在仍在生效。
CREATE OR REPLACE VIEW prompt_guard_record_workflow AS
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
-- 按原始请求的实际拦截判定，不依赖当前锁或事件写入。即使父事件关联缺失，后续锁命中也不单独生成待办。
CROSS JOIN LATERAL (SELECT active.id IS NOT NULL OR d.request_id IS NOT NULL
    OR coalesce(source.prompt_guard_summary->'upstreamPolicy'->>'code' IN ('cyber_policy', 'content_policy_violation'), false)
    OR coalesce(source.prompt_guard_action = 'block'
        AND source.prompt_guard_summary->>'reasonCode' IS DISTINCT FROM 'prompt_guard_conversation_locked', false)
    AS required) risk
LEFT JOIN LATERAL (
    SELECT count(*) AS count FROM prompt_guard_incidents child WHERE child.parent_request_id = e.request_id
        AND EXISTS (SELECT 1 FROM model_requests retained WHERE retained.id = child.request_id)
) followup ON true;
