//! Usage 明细、诊断与过滤查询族

use super::super::*;
use serde_json::Value;

const MODEL_DIAGNOSTIC_DIMENSION_SQL: &str =
    "coalesce(mr.upstream_model_id, mr.requested_model_id)";

pub(crate) fn push_usage_filter(
    query: &mut QueryBuilder<Postgres>,
    filter: &UsageRecordFilter,
    alias: &str,
) {
    if let Some(source) = &filter.error_source {
        query
            .push(" and ")
            .push(usage_error_origin_sql().replace("mr.", &format!("{alias}.")))
            .push(" = ")
            .push_bind(source.clone());
    }
    // HTTP 状态与最终结果独立：200 响应开始后仍可能发生流中断。
    if let Some(class) = filter.http_class {
        query
            .push(format!(
                " and coalesce({alias}.client_status_code,{alias}.upstream_status_code) between "
            ))
            .push_bind(i32::from(class) * 100)
            .push(" and ")
            .push_bind(i32::from(class) * 100 + 99);
    }
    if let Some(code) = &filter.error_code {
        query.push(format!(" and coalesce(nullif({alias}.provider_error_code,''),nullif({alias}.error_kind,''),{alias}.outcome) = "))
            .push_bind(code.clone());
    }
    if let Some(retried) = filter.retried {
        query.push(format!(
            " and {alias}.attempt_count {} 1",
            if retried { ">" } else { "<=" }
        ));
    }
    if let Some(value) = &filter.client_api_key_name {
        query.push(format!(" and {alias}.client_api_key_name_snapshot like "));
        query.push_bind(literal_contains_pattern(value));
        query.push(" escape '\\'");
    }
    if let Some(value) = &filter.client_api_key_ref {
        query.push(format!(" and {alias}.client_api_key_ref = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = &filter.request_id {
        query.push(format!(" and {alias}.id = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = &filter.provider_account_ref {
        query.push(format!(" and {alias}.provider_account_ref = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = &filter.endpoint {
        query
            .push(format!(" and {alias}.endpoint = "))
            .push_bind(value.clone());
    }
    if let Some(value) = &filter.operation {
        query.push(format!(" and {alias}.operation = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = &filter.provider_kind {
        query.push(format!(" and {alias}.provider_kind = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = &filter.model {
        query.push(format!(" and ({alias}.requested_model_id = "));
        query.push_bind(value.clone());
        query.push(format!(" or {alias}.upstream_model_id = "));
        query.push_bind(value.clone());
        query.push(")");
    }
    // 名称与邮箱只读取请求历史快照；不关联当前账号，确保改名或删除不改变历史结果
    for (value, first, second) in [
        (
            &filter.provider_account_search,
            "provider_account_name_snapshot",
            "provider_account_email_snapshot",
        ),
        (
            &filter.model_contains,
            "requested_model_id",
            "upstream_model_id",
        ),
    ] {
        let Some(value) = value else { continue };
        let pattern = literal_contains_pattern(value);
        query.push(format!(" and ({alias}.{first} like "));
        query.push_bind(pattern.clone());
        query.push(format!(" escape '\\' or {alias}.{second} like "));
        query.push_bind(pattern);
        query.push(" escape '\\')");
    }
    if let Some(value) = &filter.outcome {
        query.push(format!(" and {alias}.outcome = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = filter.status_code {
        query.push(format!(" and ({alias}.client_status_code = "));
        query.push_bind(i32::from(value));
        query.push(format!(" or {alias}.upstream_status_code = "));
        query.push_bind(i32::from(value));
        query.push(")");
    }
    if let Some(value) = &filter.transport {
        match value.as_str() {
            // 原型的传输筛选描述客户端响应形态；WebSocket 与 SSE 均属于流式。
            "stream" => {
                query.push(format!(
                    " and {alias}.client_transport in ('http_sse','websocket')"
                ));
            }
            "plain" => {
                query.push(format!(" and {alias}.client_transport = 'http_json'"));
            }
            _ => {
                query
                    .push(format!(" and ({alias}.client_transport = "))
                    .push_bind(value.clone());
                query
                    .push(format!(" or {alias}.upstream_transport = "))
                    .push_bind(value.clone())
                    .push(")");
            }
        }
    }
    if let Some(value) = filter.attempt_index {
        query.push(format!(" and ({alias}.attempt_count = "));
        query.push_bind(i32::try_from(value).unwrap_or(i32::MAX));
        query.push(format!(
            " or exists (select 1 from ops_events attempt_event
                          where attempt_event.model_request_id = {alias}.id
                            and attempt_event.attempt_index = "
        ));
        query.push_bind(i32::try_from(value).unwrap_or(i32::MAX));
        query.push("))");
    }
    if let Some(value) = &filter.response_id {
        query.push(format!(" and ({alias}.client_response_id = "));
        query.push_bind(value.as_bytes().to_vec());
        query.push(format!(" or {alias}.upstream_response_id = "));
        query.push_bind(value.as_bytes().to_vec());
        query.push(")");
    }
    if let Some(value) = &filter.upstream_request_id {
        query.push(format!(" and {alias}.upstream_request_id = "));
        query.push_bind(value.clone());
    }
    if let Some(value) = &filter.search {
        let pattern = literal_contains_pattern(value);
        query.push(format!(" and ({alias}.requested_model_id like "));
        query.push_bind(pattern.clone());
        for column in [
            "id",
            "upstream_model_id",
            "client_api_key_ref",
            "provider_account_ref",
            "provider_account_email_snapshot",
            "provider_account_name_snapshot",
        ] {
            query.push(format!(" escape '\\' or {alias}.{column} like "));
            query.push_bind(pattern.clone());
        }
        query.push(" escape '\\'");

        query
            .push(format!(" or {alias}.client_api_key_name_snapshot ilike "))
            .push_bind(pattern)
            .push(" escape '\\'");
        query.push(")");
    }
}

// 阈值来自完整筛选范围的 CTE；明细的时间分段与分页不能改变费用高亮。
pub(crate) const USAGE_LIST_RECORD_SELECT: &str =
    "select mr.id, mr.attempt_count,
            case when mr.cost_amount is not null and mr.cost_currency is not null then
              mr.cost_amount > (select p95 from cost_thresholds costs where costs.cost_currency = mr.cost_currency)
            end as above_cost_p95,
            mr.client_api_key_ref, mr.outcome, mr.provider_error_code as error_code, mr.error_message, mr.client_status_code, mr.client_api_key_name_snapshot as client_api_key_name, mr.endpoint, mr.client_transport, mr.requested_model_id,
            mr.error_kind, mr.upstream_status_code,
            facts.has_upstream_error, facts.websocket_close_code,
            mr.continuation_unavailable_reason, mr.upstream_connection_exit_reason,
            (mr.recovery_request_id is not null and mr.recovered_at is not null) as recovered,
            mr.provider_kind, mr.provider_account_ref,
            mr.provider_account_name_snapshot as provider_account_name,
            mr.provider_account_email_snapshot as provider_account_email,
            mr.provider_account_notes_snapshot as provider_account_notes,
            mr.provider_account_plan_type_snapshot as provider_account_plan_type,
            mr.provider_account_authentication_kind_snapshot
              as provider_account_authentication_kind,
            mr.upstream_model_id, mr.upstream_transport, mr.service_tier,
            mr.input_tokens, mr.output_tokens, mr.cached_input_tokens, mr.cache_write_input_tokens,
            jsonb_build_object(
              'ordinaryInput', mr.provider_observation_json #> '{rawUsage,input_tokens}',
              'openai30m', mr.provider_observation_json #> '{rawUsage,input_tokens_details,cache_write_tokens_details,ttl_30m_tokens}',
              'openai12h', mr.provider_observation_json #> '{rawUsage,input_tokens_details,cache_write_tokens_details,ttl_12h_tokens}',
              'anthropic5m', mr.provider_observation_json #> '{rawUsage,cache_creation,ephemeral_5m_input_tokens}',
              'anthropic1h', mr.provider_observation_json #> '{rawUsage,cache_creation,ephemeral_1h_input_tokens}'
            ) as token_details_json,
            mr.reasoning_output_tokens, mr.image_input_tokens, mr.image_output_tokens,
            mr.total_tokens, mr.billing_snapshot_json, mr.cost_source, mr.cost_amount::text, mr.cost_currency,
            jsonb_build_object(
              'kind', mr.provider_observation_json -> 'billingKind',
              'costBreakdown', mr.provider_observation_json -> 'costBreakdown',
              'pricing', mr.provider_observation_json -> 'pricing'
            ) as recorded_billing_json,
            mr.transport_decision_wait_ms, mr.connect_ms, mr.headers_ms,
            mr.first_event_ms, mr.first_reasoning_ms, mr.first_text_ms, mr.first_token_ms,
            mr.provider_processing_ms, mr.upstream_response_ms,
            mr.upstream_api_overhead_ms, mr.upstream_engine_ms, mr.latency_ms, mr.admission_decision_ms,
            mr.account_selection_wait_ms, mr.capacity_used_slots, mr.capacity_total_slots,
            host(mr.client_ip) as client_ip, mr.user_agent,
            mr.reasoning_effort, mr.reasoning_preset,
       mr.request_observation_json #>> '{request,thinkingMode}' as thinking_mode,
       mr.provider_observation_json #>> '{rawUsage,speed}' as speed,
       (mr.request_observation_json #>> '{request,thinkingBudgetTokens}')::bigint as thinking_budget_tokens,
       (mr.request_observation_json #>> '{request,reasoningObserved}')::boolean as reasoning_observed, mr.subagent_kind, mr.compact,
            mr.started_at, mr.completed_at
     from model_request_observations mr
     cross join lateral ";

// 列表与筛选共用已保存上游事实的解码，兼容早期的空值和非 JSON 错误详情
const SAVED_ERROR_FACTS: &str = "(select exists (
              select 1 from (values
                (saved_error.body -> 'code'),
                (saved_error.body -> 'type'),
                (saved_error.body -> 'message')
              ) as field(value)
              where jsonb_typeof(field.value) = 'string' and field.value <> '\"\"'::jsonb
            ) as has_upstream_error,
            case when saved_upstream.body ->> 'type' = 'websocket.close'
              and jsonb_typeof(saved_upstream.body -> 'code') = 'number'
              and (saved_upstream.body ->> 'code') ~ '^[0-9]{1,5}$'
              and (saved_upstream.body -> 'code') <= '65535'::jsonb
              then saved_upstream.body ->> 'code'
            end as websocket_close_code
     from lateral (
       select case when pg_input_is_valid(mr.error_details, 'jsonb') then
         case when jsonb_typeof(mr.error_details::jsonb -> 'upstream') = 'string'
           and pg_input_is_valid(mr.error_details::jsonb ->> 'upstream', 'jsonb')
           then (mr.error_details::jsonb ->> 'upstream')::jsonb
         end
       end as body
       -- 保留子查询边界，让错误字段和关闭码复用同一行已解码的上游正文
       offset 0
     ) saved_upstream
     cross join lateral (
       select coalesce(saved_upstream.body -> 'error', saved_upstream.body #> '{response,error}') as body
     ) saved_error) facts";

pub(crate) const USAGE_RECORD_DETAIL_SELECT: &str =
    "select mr.id, mr.client_api_key_ref, mr.config_revision,
            mr.routing_scope, mr.routing_group_refs, mr.routing_group_names_snapshot,
            mr.protocol, mr.operation,
            mr.endpoint, mr.client_transport, mr.requested_model_id,
            mr.provider_kind, mr.provider_account_ref,
            mr.provider_account_name_snapshot as provider_account_name,
            mr.provider_account_email_snapshot as provider_account_email,
            mr.provider_account_authentication_kind_snapshot
              as provider_account_authentication_kind,
            mr.upstream_model_id, mr.upstream_transport, mr.http_version, mr.websocket_pool,
            mr.service_tier, mr.provider_observation_json, mr.diagnostic_trace_json,
            jsonb_build_object(
              'kind', mr.provider_observation_json -> 'billingKind',
              'costBreakdown', mr.provider_observation_json -> 'costBreakdown',
              'pricing', mr.provider_observation_json -> 'pricing'
            ) as recorded_billing_json,
            mr.attempt_count, mr.upstream_send_state, mr.downstream_committed_at,
            mr.outcome, mr.client_status_code, mr.upstream_status_code,
            mr.client_response_id, mr.upstream_request_id, mr.upstream_response_id,
            mr.error_kind, mr.provider_error_code, mr.error_message, mr.retry_after_ms,
            mr.error_details, mr.continuation_unavailable_reason, mr.upstream_connection_exit_reason,
            (mr.recovery_request_id is not null and mr.recovered_at is not null) as recovered,
            mr.input_tokens, mr.output_tokens, mr.cached_input_tokens, mr.cache_write_input_tokens,
            jsonb_build_object(
              'ordinaryInput', mr.provider_observation_json #> '{rawUsage,input_tokens}',
              'openai30m', mr.provider_observation_json #> '{rawUsage,input_tokens_details,cache_write_tokens_details,ttl_30m_tokens}',
              'openai12h', mr.provider_observation_json #> '{rawUsage,input_tokens_details,cache_write_tokens_details,ttl_12h_tokens}',
              'anthropic5m', mr.provider_observation_json #> '{rawUsage,cache_creation,ephemeral_5m_input_tokens}',
              'anthropic1h', mr.provider_observation_json #> '{rawUsage,cache_creation,ephemeral_1h_input_tokens}'
            ) as token_details_json,
            mr.reasoning_output_tokens, mr.image_input_tokens, mr.image_output_tokens,
            mr.total_tokens, mr.billing_snapshot_json, mr.cost_source, mr.cost_amount::text,
            mr.cost_currency, mr.transport_decision_wait_ms, mr.connect_ms, mr.headers_ms,
            mr.first_event_ms, mr.first_reasoning_ms, mr.first_text_ms, mr.first_token_ms,
            mr.provider_processing_ms, mr.upstream_response_ms,
            mr.upstream_api_overhead_ms, mr.upstream_engine_ms, mr.latency_ms, mr.admission_decision_ms,
            mr.account_selection_wait_ms, mr.capacity_used_slots, mr.capacity_total_slots,
            host(mr.client_ip) as client_ip,
            mr.user_agent, mr.reasoning_effort, mr.reasoning_preset,
       mr.request_observation_json #>> '{request,thinkingMode}' as thinking_mode,
       mr.provider_observation_json #>> '{rawUsage,speed}' as speed,
       (mr.request_observation_json #>> '{request,thinkingBudgetTokens}')::bigint as thinking_budget_tokens,
       (mr.request_observation_json #>> '{request,reasoningObserved}')::boolean as reasoning_observed, mr.request_kind,
            mr.subagent_kind, mr.compact, mr.image_generation_requested,
            mr.image_generation_succeeded, mr.started_at, mr.effective_recovery_lease_expires_at as deadline_at, mr.completed_at
     from model_request_observations mr";

pub(crate) async fn list_usage_records(
    connection: &mut ObservabilityConnection,
    query: UsageRecordQuery,
) -> StoreResult<UsageRecordPage> {
    query.filter.validate()?;
    let mut snapshot = AnalyticsSnapshot::new_for_accounts(connection).await?;
    // 第一页未填满时，当前快照中的行数已是精确总数，无需再次扫描计数
    let (total, items) = if query.sort != admin_observability::UsageSort::default() {
        // 指标排序必须覆盖整个筛选集，不能沿用只适用于时间倒序的时间分段定位。
        let total =
            count_usage_records(&mut *snapshot.tx, query.range, &query.filter, query.status)
                .await?;
        let items = list_usage_record_items(&mut *snapshot.tx, &query, Some(total)).await?;
        (total, items)
    } else if query.current_page == 1 {
        let items = list_usage_record_items(&mut *snapshot.tx, &query, None).await?;
        let total = if items.len() < usize::from(query.page_size.get()) {
            items.len() as u64
        } else if let Some(counts) = projected_usage_counts(&mut snapshot, &query).await? {
            counts.values().try_fold(0_u64, |sum, count| {
                sum.checked_add(*count)
                    .ok_or_else(|| invalid("usage count overflows u64"))
            })?
        } else {
            count_usage_records(&mut *snapshot.tx, query.range, &query.filter, query.status).await?
        };
        (total, items)
    } else {
        let (total, page) =
            if let Some(counts) = projected_usage_counts(&mut snapshot, &query).await? {
                time_page_from_segments(
                    counts.into_iter().rev(),
                    query.range,
                    observability_page_offset(query.current_page, query.page_size)?,
                    query.page_size,
                    TimeDelta::minutes(15),
                )?
            } else {
                usage_time_page(&mut snapshot.tx, &query).await?
            };
        let items = match page {
            Some(page) => list_usage_record_items_at(&mut *snapshot.tx, &query, page).await?,
            None => Vec::new(),
        };
        (total, items)
    };
    snapshot.finish().await?;
    Ok(UsageRecordPage {
        items,
        current_page: query.current_page,
        page_size: query.page_size.get(),
        total,
    })
}

async fn projected_usage_counts(
    snapshot: &mut AnalyticsSnapshot<'_>,
    query: &UsageRecordQuery,
) -> StoreResult<Option<BTreeMap<DateTime<Utc>, u64>>> {
    use admin_observability::UsageRecordStatus;
    if !matches!(
        query.status,
        UsageRecordStatus::Success | UsageRecordStatus::All
    ) {
        return Ok(None);
    }
    let Some(mut counts) = snapshot
        .completed_request_counts(query.range, &query.filter)
        .await?
    else {
        return Ok(None);
    };
    if query.status == UsageRecordStatus::All {
        // 完整交付计数加上其补集；未交付成功也可能有消耗，必须保留在全部记录中。
        let mut statement = QueryBuilder::<Postgres>::new(
            "select date_bin(interval '15 minutes',mr.started_at,timestamptz 'epoch') as bucket_start,
                    count(*)::bigint as request_count
             from model_request_observations mr where mr.started_at >= ",
        );
        statement.push_bind(query.range.start);
        statement.push(" and mr.started_at < ");
        statement.push_bind(query.range.end);
        statement
            .push(" and not coalesce((")
            .push(completed_usage_fact_predicate("mr"))
            .push("), false)");
        push_non_success_count_filter(&mut statement, &query.filter);
        statement.push(" group by bucket_start");
        let rows = statement
            .build()
            .fetch_all(&mut *snapshot.tx)
            .await
            .map_err(|source| postgres_unavailable("count non-success usage records", source))?;
        for row in rows {
            let count = counts.entry(get(&row, "bucket_start")?).or_default();
            *count = count
                .checked_add(to_u64(get(&row, "request_count")?)?)
                .ok_or_else(|| invalid("usage count overflows u64"))?;
        }
    }
    Ok(Some(counts))
}

pub(crate) async fn list_usage_record_items<'e, E: sqlx::Executor<'e, Database = Postgres>>(
    executor: E,
    query: &UsageRecordQuery,
    total: Option<u64>,
) -> StoreResult<Vec<UsageListRecord>> {
    let page = TimePage {
        range: query.range,
        offset: observability_page_offset(query.current_page, query.page_size)?,
        total,
    };
    list_usage_record_items_at(executor, query, page).await
}

async fn list_usage_record_items_at<'e, E: sqlx::Executor<'e, Database = Postgres>>(
    executor: E,
    query: &UsageRecordQuery,
    page: TimePage,
) -> StoreResult<Vec<UsageListRecord>> {
    query.filter.validate()?;
    let mut offset = page.offset;
    let mut limit = i64::from(query.page_size.get());
    let mut ascending = false;
    if let Some(total) = page.total {
        let total = i64::try_from(total).map_err(|_| invalid("usage count overflows i64"))?;
        if offset >= total {
            return Ok(Vec::new());
        }
        limit = limit.min(total - offset);
        let reverse_offset = total - offset - limit;
        // 精确总数与候选页共用快照，尾页可从时间索引另一端读取而不改变页码语义
        if query.sort == admin_observability::UsageSort::default() && reverse_offset < offset {
            offset = reverse_offset;
            ascending = true;
        }
    }
    use admin_observability::{UsageSortDirection, UsageSortField};
    let expression = match query.sort.field {
        UsageSortField::Time => "mr.started_at",
        UsageSortField::Tokens => "mr.total_tokens",
        // 两个平台的账本 input_tokens 均包含缓存读写；Anthropic 原生输入已在采集层归一化。
        UsageSortField::CacheHitRate => {
            "mr.cached_input_tokens::numeric / nullif(mr.input_tokens, 0)"
        }
        UsageSortField::FirstToken => "mr.first_token_ms",
        UsageSortField::FirstText => "mr.first_text_ms",
        UsageSortField::Latency => "mr.latency_ms",
        UsageSortField::Cost => "mr.cost_amount",
    };
    let direction = if query.sort.direction == UsageSortDirection::Asc {
        " asc"
    } else {
        " desc"
    };
    let selected_direction = if ascending { " asc" } else { direction };
    // percentile_disc 保留 numeric 金额；阈值按完整范围与币种计算，样本不足保持未知。
    let mut statement = QueryBuilder::<Postgres>::new(
        "with cost_thresholds as materialized (select mr.cost_currency, percentile_disc(0.95) within group (order by mr.cost_amount) as p95 from model_request_observations mr where mr.cost_amount is not null and mr.cost_currency is not null and mr.started_at >= ",
    );
    statement
        .push_bind(query.range.start)
        .push(" and mr.started_at < ")
        .push_bind(query.range.end);
    push_usage_record_status(&mut statement, query.status);
    push_usage_filter(&mut statement, &query.filter, "mr");
    statement.push(" group by mr.cost_currency having count(*) >= 5), candidate_page as materialized (select mr.id, mr.started_at, mr.cost_currency as sort_currency, ");
    statement
        .push(expression)
        .push(" as sort_value from model_request_observations mr");
    statement.push(" where mr.started_at >= ");
    statement.push_bind(page.range.start);
    statement.push(" and mr.started_at < ");
    statement.push_bind(page.range.end);
    push_usage_record_status(&mut statement, query.status);
    push_usage_filter(&mut statement, &query.filter, "mr");
    statement.push(" order by ");
    // 不把不同货币的数值当作可直接比较的金额；未知金额和未知指标始终排在末尾。
    if query.sort.field == UsageSortField::Cost {
        statement.push("sort_currency asc nulls last, ");
    }
    statement
        .push("sort_value")
        .push(selected_direction)
        .push(" nulls last, mr.id")
        .push(selected_direction)
        .push(" limit ");
    statement.push_bind(limit);
    statement.push(" offset ");
    statement.push_bind(offset);
    statement.push(") ");
    statement
        .push(USAGE_LIST_RECORD_SELECT)
        .push(SAVED_ERROR_FACTS);
    statement.push(" join candidate_page page on page.id = mr.id order by ");
    if query.sort.field == UsageSortField::Cost {
        statement.push("page.sort_currency asc nulls last, ");
    }
    statement
        .push("page.sort_value")
        .push(direction)
        .push(" nulls last, page.id")
        .push(direction);
    let rows = statement
        .build()
        .fetch_all(executor)
        .await
        .map_err(|source| postgres_unavailable("list usage records", source))?;
    let items = rows
        .iter()
        .map(usage_list_record_from_row)
        .collect::<StoreResult<Vec<_>>>()?;
    Ok(items)
}

// 页码保持全局精确排名，实际明细读取只落在覆盖该页的时间区间
pub(crate) struct TimePage {
    pub(crate) range: ObservabilityRange,
    pub(crate) offset: i64,
    pub(crate) total: Option<u64>,
}

pub(crate) fn time_page_from_counts(
    rows: &[sqlx::postgres::PgRow],
    range: ObservabilityRange,
    offset: i64,
    page_size: ObservabilityPageSize,
) -> StoreResult<(u64, Option<TimePage>)> {
    let counts = rows
        .iter()
        .map(|row| {
            Ok((
                get(row, "bucket_start")?,
                to_u64(get(row, "request_count")?)?,
            ))
        })
        .collect::<StoreResult<Vec<_>>>()?;
    time_page_from_segments(counts, range, offset, page_size, TimeDelta::minutes(1))
}

fn time_page_from_segments(
    counts: impl IntoIterator<Item = (DateTime<Utc>, u64)>,
    range: ObservabilityRange,
    offset: i64,
    page_size: ObservabilityPageSize,
    width: TimeDelta,
) -> StoreResult<(u64, Option<TimePage>)> {
    let offset = u64::try_from(offset).map_err(|_| invalid("negative page offset"))?;
    let end = offset
        .checked_add(u64::from(page_size.get()))
        .ok_or_else(|| invalid("page range overflows u64"))?;
    let mut total = 0_u64;
    let mut page = None;
    let mut selected_count = 0_u64;
    for (bucket, count) in counts {
        let next = total
            .checked_add(count)
            .ok_or_else(|| invalid("request count overflows u64"))?;
        if next > offset && total < end {
            let selected = page.get_or_insert_with(|| TimePage {
                range: ObservabilityRange {
                    start: bucket.max(range.start),
                    end: (bucket + width).min(range.end),
                },
                offset: (offset - total) as i64,
                total: None,
            });
            selected.range.start = bucket.max(range.start);
            selected_count += count;
        }
        total = next;
    }
    if let Some(page) = &mut page {
        page.total = Some(selected_count);
    }
    Ok((total, page))
}

async fn usage_time_page(
    connection: &mut PgConnection,
    query: &UsageRecordQuery,
) -> StoreResult<(u64, Option<TimePage>)> {
    let offset = observability_page_offset(query.current_page, query.page_size)?;
    let mut statement = usage_counts_query(query.range, &query.filter, query.status, true);
    let rows = statement
        .build()
        .fetch_all(connection)
        .await
        .map_err(|source| postgres_unavailable("locate usage page", source))?;
    time_page_from_counts(&rows, query.range, offset, query.page_size)
}

pub(crate) async fn count_usage_records<'e, E: sqlx::Executor<'e, Database = Postgres>>(
    executor: E,
    range: ObservabilityRange,
    filter: &UsageRecordFilter,
    status: admin_observability::UsageRecordStatus,
) -> StoreResult<u64> {
    let mut statement = usage_counts_query(range, filter, status, false);
    let total = statement
        .build_query_scalar::<i64>()
        .fetch_one(executor)
        .await
        .map_err(|source| postgres_unavailable("count usage records", source))?;
    to_u64(total)
}

fn usage_counts_query(
    range: ObservabilityRange,
    filter: &UsageRecordFilter,
    status: admin_observability::UsageRecordStatus,
    by_minute: bool,
) -> QueryBuilder<Postgres> {
    use admin_observability::UsageRecordStatus;
    let split = status == UsageRecordStatus::All;
    let mut statement = QueryBuilder::<Postgres>::new(if split {
        if by_minute {
            "select bucket_start,sum(request_count)::bigint as request_count from ("
        } else {
            "select sum(request_count)::bigint as request_count from ("
        }
    } else {
        ""
    });
    // 完整交付与其补集互斥，计数不能漏掉上游成功但未向客户端交付的请求。
    for branch in 0..if split { 2 } else { 1 } {
        if branch > 0 {
            statement.push(" union all ");
        }
        statement.push("select ");
        if by_minute {
            statement.push(
                "date_bin(interval '1 minute',mr.started_at,timestamptz 'epoch') as bucket_start,",
            );
        }
        statement.push("count(*)::bigint as request_count from model_request_observations mr where mr.started_at >= ");
        statement.push_bind(range.start);
        statement.push(" and mr.started_at < ");
        statement.push_bind(range.end);
        if branch > 0 {
            // 使用完整交付谓词的补集，与全部记录读取一致。
            statement
                .push(" and not coalesce((")
                .push(completed_usage_fact_predicate("mr"))
                .push("), false)");
        } else {
            push_usage_record_status(
                &mut statement,
                if split {
                    UsageRecordStatus::Success
                } else {
                    status
                },
            );
        }
        if branch > 0 || matches!(status, UsageRecordStatus::Error(_)) {
            push_non_success_count_filter(&mut statement, filter);
        } else {
            push_usage_filter(&mut statement, filter, "mr");
        }
        if by_minute {
            statement.push(" group by bucket_start");
        }
    }
    if split {
        statement.push(") counts");
        if by_minute {
            statement.push(" group by bucket_start");
        }
    }
    if by_minute {
        statement.push(" order by bucket_start desc");
    }
    statement
}

fn push_non_success_count_filter(
    statement: &mut QueryBuilder<Postgres>,
    filter: &UsageRecordFilter,
) {
    let model_filter = UsageRecordFilter {
        provider_kind: filter.provider_kind.clone(),
        model: filter.model.clone(),
        outcome: filter.outcome.clone(),
        ..Default::default()
    };
    let Some(model) = filter.model.as_ref().filter(|_| *filter == model_filter) else {
        push_usage_filter(statement, filter, "mr");
        return;
    };
    let outcome_only = UsageRecordFilter {
        outcome: filter.outcome.clone(),
        ..Default::default()
    };
    push_usage_filter(statement, &outcome_only, "mr");
    // outcome 索引没有模型或供应方字段；用同一记录的三列等值探测现有索引，避免大批错误回宽表
    // 其他筛选仍需读取源行，继续使用原谓词；两个 EXISTS 的 OR 不会重复计算双模型匹配
    statement.push(" and (");
    for (index, column) in ["requested_model_id", "upstream_model_id"]
        .iter()
        .enumerate()
    {
        if index > 0 {
            statement.push(" or ");
        }
        statement.push(format!(
            "exists(select 1 from model_requests modeled where modeled.{column}="
        ));
        statement.push_bind(model.clone());
        statement.push(" and modeled.started_at=mr.started_at and modeled.id=mr.id");
        if let Some(provider) = &filter.provider_kind {
            // 放在模型候选内，避免外层同表 EXISTS 被合并为 mr.provider_kind 而重新回宽表
            statement.push(
                " and exists(select 1 from model_requests provided where provided.provider_kind=",
            );
            statement.push_bind(provider.clone());
            statement
                .push(" and provided.started_at=modeled.started_at and provided.id=modeled.id)");
        }
        statement.push(")");
    }
    statement.push(")");
}

pub(crate) async fn usage_record_detail(
    connection: &mut PgConnection,
    request_id: &str,
) -> StoreResult<UsageRecordDetail> {
    require_nonempty("model request", "id", request_id)?;
    validate_text(request_id, MAX_FILTER_BYTES, "request ID")?;
    let mut statement = QueryBuilder::<Postgres>::new(USAGE_RECORD_DETAIL_SELECT);
    statement.push(" where mr.id = ");
    statement.push_bind(request_id.to_owned());
    let row = statement
        .build()
        .fetch_optional(&mut *connection)
        .await
        .map_err(|source| postgres_unavailable("load usage record detail", source))?
        .ok_or_else(|| StoreError::NotFound {
            source: None,
            entity: "model request",
            id: request_id.to_owned(),
        })?;
    let request = usage_record_from_row(&row)?;
    let rows = sqlx::query(
        "select id, attempt_index, component, operation,
                provider_kind, provider_account_ref,
                provider_account_name_snapshot as provider_account_name,
                provider_account_email_snapshot as provider_account_email,
                provider_account_authentication_kind_snapshot
                  as provider_account_authentication_kind,
                upstream_model_id,
                failure_kind, status_code, provider_error_code, retry_after_ms,
                upstream_request_id, latency_ms, message, created_at
         from ops_events where model_request_id = $1
         order by attempt_index, created_at, id",
    )
    .bind(request_id)
    .fetch_all(&mut *connection)
    .await
    .map_err(|source| postgres_unavailable("load usage attempt observations", source))?;
    let mut attempts = rows
        .iter()
        .map(intermediate_attempt_from_row)
        .collect::<StoreResult<Vec<_>>>()?;
    if request.attempt_count > 0 {
        attempts.push(final_attempt_from_request(&request));
    }
    let trace: Option<Value> = row
        .try_get("diagnostic_trace_json")
        .map_err(|source| postgres_unavailable("decode request trace", source))?;
    let related_requests = sqlx::query_scalar::<_, Value>(
        "select jsonb_build_object('requestId', related.id, 'outcome', related.outcome,
             'relation', case when related.id = current.recovery_request_id then 'recovered_by' else 'recovers' end,
             'completedAt', related.completed_at)
         from model_request_observations current join model_request_observations related
           on related.id = current.recovery_request_id or related.recovery_request_id = current.id
         where current.id = $1 order by related.started_at limit 20"
    ).bind(request_id).fetch_all(&mut *connection).await
        .map_err(|source| postgres_unavailable("load related recovery requests", source))?;
    Ok(UsageRecordDetail {
        request,
        attempts,
        trace,
        related_requests,
    })
}

pub(crate) async fn usage_execution_context(
    connection: &mut PgConnection,
    request_id: &str,
) -> StoreResult<Option<gateway_admin::model::request_context::RequestExecutionContext>> {
    // 使用请求冻结的全局配置；导入格式的内部占位值不能冒充真实历史版本。
    let row = sqlx::query(
        "select execution_context_json,
            case when execution_context_json->>'source' = 'usage_import' then null
                else request_observation_json #>> '{request,configRevision}' end as config_revision
         from model_requests where id = $1",
    )
    .bind(request_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|source| postgres_unavailable("load request execution context", source))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let context: Option<Value> = row
        .try_get("execution_context_json")
        .map_err(|source| postgres_unavailable("decode request execution context", source))?;
    let mut context: gateway_admin::model::request_context::RequestExecutionContext = match context
    {
        Some(value) => serde_json::from_value(value).map_err(|source| {
            postgres_unavailable(
                "decode request execution context",
                sqlx::Error::Decode(Box::new(source)),
            )
        })?,
        None => Default::default(),
    };
    let revision: Option<String> = row
        .try_get("config_revision")
        .map_err(|source| postgres_unavailable("decode request configuration revision", source))?;
    context.config_revision = revision
        .map(|revision| revision.parse())
        .transpose()
        .map_err(|source| {
            postgres_unavailable(
                "decode request configuration revision",
                sqlx::Error::Decode(Box::new(source)),
            )
        })?;
    Ok(Some(context))
}

pub(crate) fn intermediate_attempt_from_row(
    row: &sqlx::postgres::PgRow,
) -> StoreResult<UsageAttemptObservation> {
    Ok(UsageAttemptObservation {
        source: "ops_event".to_owned(),
        id: get(row, "id")?,
        attempt_index: to_u32(get(row, "attempt_index")?)?,
        component: get(row, "component")?,
        operation: get(row, "operation")?,
        provider_kind: get(row, "provider_kind")?,
        provider_account_ref: get(row, "provider_account_ref")?,
        provider_account_name: get(row, "provider_account_name")?,
        provider_account_email: get(row, "provider_account_email")?,
        provider_account_authentication_kind: get(row, "provider_account_authentication_kind")?,
        upstream_model_id: get(row, "upstream_model_id")?,
        upstream_transport: None,
        upstream_send_state: None,
        outcome: admin_observability::RequestOutcome::Failed,
        downstream_committed: None,
        status_code: optional_status(row, "status_code")?,
        provider_error_code: get(row, "provider_error_code")?,
        failure_kind: get(row, "failure_kind")?,
        retry_after_ms: optional_unsigned(row, "retry_after_ms")?,
        upstream_request_id: get(row, "upstream_request_id")?,
        latency_ms: optional_unsigned(row, "latency_ms")?,
        message: get(row, "message")?,
        input_tokens: None,
        output_tokens: None,
        cached_input_tokens: None,
        cache_write_input_tokens: None,
        reasoning_output_tokens: None,
        total_tokens: None,
        cost_source: None,
        cost_amount: None,
        cost_currency: None,
        occurred_at: get(row, "created_at")?,
    })
}

pub(crate) fn final_attempt_from_request(request: &UsageRecord) -> UsageAttemptObservation {
    UsageAttemptObservation {
        source: "model_request".to_owned(),
        id: format!("{}:final", request.id),
        attempt_index: request.attempt_count,
        component: "model_request".to_owned(),
        operation: request.operation.clone(),
        provider_kind: request.provider_kind.clone(),
        provider_account_ref: request.provider_account_ref.clone(),
        provider_account_name: request.provider_account_name.clone(),
        provider_account_email: request.provider_account_email.clone(),
        provider_account_authentication_kind: request.provider_account_authentication_kind.clone(),
        upstream_model_id: request.upstream_model_id.clone(),
        upstream_transport: request.upstream_transport.clone(),
        upstream_send_state: Some(request.upstream_send_state.clone()),
        outcome: request.outcome.clone(),
        downstream_committed: Some(request.downstream_committed_at.is_some()),
        status_code: request.upstream_status_code.or(request.client_status_code),
        provider_error_code: request.provider_error_code.clone(),
        failure_kind: request.error_kind.clone(),
        retry_after_ms: request.retry_after_ms,
        upstream_request_id: request.upstream_request_id.clone(),
        latency_ms: request.latency_ms,
        message: request.error_message.clone(),
        input_tokens: request.input_tokens,
        output_tokens: request.output_tokens,
        cached_input_tokens: request.cached_input_tokens,
        cache_write_input_tokens: request.cache_write_input_tokens,
        reasoning_output_tokens: request.reasoning_output_tokens,
        total_tokens: request.total_tokens,
        cost_source: Some(request.cost_source.clone()),
        cost_amount: request.cost_amount.clone(),
        cost_currency: request.cost_currency.clone(),
        occurred_at: request.completed_at.unwrap_or(request.started_at),
    }
}

pub(crate) fn push_diagnostic_dimension_filter(
    statement: &mut QueryBuilder<Postgres>,
    dimension: DiagnosticDimension,
) {
    match dimension {
        DiagnosticDimension::Source => {
            statement.push(" and mr.outcome in ('failed','incomplete')");
        }
        DiagnosticDimension::Endpoint => {
            statement.push(" and nullif(mr.endpoint,'') is not null");
        }
        DiagnosticDimension::Failure => {
            statement.push(" and mr.error_kind is not null");
        }
        DiagnosticDimension::Model => {
            statement.push(" and ");
            statement.push(MODEL_DIAGNOSTIC_DIMENSION_SQL);
            statement.push(" is not null");
        }
        DiagnosticDimension::Status => {
            statement
                .push(" and coalesce(mr.upstream_status_code, mr.client_status_code) is not null");
        }
        DiagnosticDimension::Provider
        | DiagnosticDimension::Account
        | DiagnosticDimension::ApiKey
        | DiagnosticDimension::Transport => {}
    }
}

fn push_usage_record_status(
    statement: &mut QueryBuilder<Postgres>,
    status: admin_observability::UsageRecordStatus,
) {
    use admin_observability::UsageRecordStatus;
    match status {
        UsageRecordStatus::Success => push_completed_usage_fact_filter(statement, "mr"),
        UsageRecordStatus::Error(origin) => {
            statement.push(" and mr.outcome in ('failed', 'incomplete')");
            if let Some(origin) = origin {
                push_usage_error_origin(statement, origin);
            }
        }
        UsageRecordStatus::ClientError => {
            statement.push(
                " and coalesce(mr.client_status_code, mr.upstream_status_code) between 400 and 499",
            );
        }
        UsageRecordStatus::RateLimited => {
            statement.push(" and coalesce(mr.client_status_code, mr.upstream_status_code) = 429");
        }
        UsageRecordStatus::ServerError => {
            statement.push(
                " and coalesce(mr.client_status_code, mr.upstream_status_code) between 500 and 599",
            );
        }
        UsageRecordStatus::Incomplete => {
            statement.push(" and mr.outcome = 'incomplete'");
        }
        UsageRecordStatus::Cancelled => {
            statement.push(" and mr.outcome = 'cancelled'");
        }
        UsageRecordStatus::Abnormal => {
            statement.push(" and (mr.outcome in ('failed','incomplete') or mr.attempt_count > 1)");
        }
        UsageRecordStatus::Running => {
            statement.push(" and mr.outcome = 'running'");
        }
        UsageRecordStatus::All => {}
    }
}

/// 记录筛选与异步事实投影共享同一来源规则，避免诊断分组和详情分类不一致。
pub(crate) fn usage_error_origin_sql() -> String {
    use admin_observability::{UsageErrorEvidence::*, UsageErrorOrigin};
    let mut sql = String::from("case");
    // 所有值来自封闭的业务枚举；没有请求输入或凭据参与 SQL 拼接。
    let list = |values: &[&str]| {
        values
            .iter()
            .map(|value| format!("'{}'", value.replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(",")
    };
    for &(evidence, origin) in UsageErrorOrigin::RULES {
        let condition = match evidence {
            ProviderErrorCode => "mr.provider_error_code <> ''".to_owned(),
            UpstreamStatusAtLeast(min) => format!("mr.upstream_status_code >= {min}"),
            SavedUpstreamErrorOrClose => format!(
                "mr.error_details is not null and (select facts.has_upstream_error or facts.websocket_close_code is not null from lateral {SAVED_ERROR_FACTS})"
            ),
            ErrorKind(values) => format!("mr.error_kind in ({})", list(values)),
            Continuation(values) => {
                format!("mr.continuation_unavailable_reason in ({})", list(values))
            }
            ConnectionExit(values) => {
                format!("mr.upstream_connection_exit_reason in ({})", list(values))
            }
        };
        sql.push_str(&format!(" when {condition} then '{}'", origin.as_str()));
    }
    sql.push_str(" else 'unknown' end");
    sql
}

fn push_usage_error_origin(
    statement: &mut QueryBuilder<Postgres>,
    origin: admin_observability::UsageErrorOrigin,
) {
    statement
        .push(" and ")
        .push(usage_error_origin_sql())
        .push(" = ")
        .push_bind(origin.as_str());
}
