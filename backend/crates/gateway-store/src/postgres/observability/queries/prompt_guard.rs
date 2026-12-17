//! 原始请求摘要查询，不创建第二套评分存储或异步投影队列。

use super::super::*;
use gateway_admin::model::prompt_guard_records::{
    PromptGuardPage, PromptGuardQuery, PromptGuardRecord, PromptGuardSummary,
};

// 复审失败包括故障放行和准备阶段失败；汇总与日志下钻必须使用同一口径。
const REVIEW_FAILURE: &str = "(prompt_guard_review_result not in ('judged', 'pending') or prompt_guard_summary->>'reasonCode' in ('prompt_guard_not_configured', 'prompt_guard_review_input_too_large', 'prompt_guard_veil_unavailable'))";

// 仅统计本地检查未完成的放行。历史解析拒绝、外部复审和限制查询故障保留各自的结果。
const SCAN_FAILURE: &str = "(prompt_guard_action = 'allow' and prompt_guard_summary->>'wouldAction' = 'unavailable' and prompt_guard_summary->>'reasonCode' in ('prompt_guard_settings_unavailable', 'prompt_guard_rules_unavailable', 'prompt_guard_scan_busy', 'prompt_guard_scan_unavailable', 'prompt_guard_unsupported_content'))";

/// 分页排序：处置队列可让仍在生效的限制优先，其余场景按时间倒序。
fn order_by(input: &PromptGuardQuery) -> &'static str {
    if input.sort.as_deref() == Some("restricted_first") {
        "guard_restricted desc, started_at desc, id desc"
    } else {
        "started_at desc, id desc"
    }
}

fn filter(query: &mut QueryBuilder<Postgres>, input: &PromptGuardQuery) {
    // 审查停用和调度提前结束没有审查事实，不能混入审查列表或未知结果告警。
    query.push(" from prompt_guard_record_workflow where outcome <> 'running' and prompt_guard_summary is not null and prompt_guard_action <> 'disabled'");
    if input.events_only {
        query.push(" and guard_needs_review");
    }
    if let Some(status) = &input.processing_status {
        query
            .push(" and guard_needs_review and guard_processing_status = ")
            .push_bind(status.clone());
    }
    if input.restriction.is_some() {
        query.push(" and guard_needs_review and guard_restricted");
    }
    // 从用量详情跳转按精确 ID 读取，不受页面默认时间窗口影响，删除仍由原有保留策略负责。
    // 处置事件覆盖保留期，不随概览近 24 小时窗口隐藏待处理或已处理的记录。
    if input.request_id.is_none()
        && input.processing_status.is_none()
        && input.restriction.is_none()
        && !input.events_only
    {
        query
            .push(" and started_at >= ")
            .push_bind(input.start)
            .push(" and started_at < ")
            .push_bind(input.end);
    }
    for (column, value) in [
        ("id", &input.request_id),
        ("client_api_key_ref", &input.client_key_id),
        ("protocol", &input.protocol),
        ("requested_model_id", &input.model),
        ("prompt_guard_action", &input.action),
        ("prompt_guard_mode", &input.mode),
        ("prompt_guard_policy_version", &input.policy_version),
        ("prompt_guard_review_result", &input.review_result),
    ] {
        if let Some(value) = value {
            if column == "prompt_guard_action" && value == "missing" {
                query.push(" and prompt_guard_summary is null");
            } else if column == "prompt_guard_action" && value == "triggered" {
                query.push(" and (prompt_guard_action not in ('allow', 'disabled') or prompt_guard_summary->>'wouldAction' in ('warn', 'block') or prompt_guard_summary->'upstreamPolicy'->>'code' is not null)");
            } else if column == "prompt_guard_action" && value == "review_failure" {
                query.push(" and ").push(REVIEW_FAILURE);
            } else if column == "prompt_guard_action" && value == "scan_failure" {
                query.push(" and ").push(SCAN_FAILURE);
            } else {
                query
                    .push(" and ")
                    .push(column)
                    .push(" = ")
                    .push_bind(value.clone());
            }
        }
    }
    if let Some(code) = &input.upstream_policy {
        if code == "any" {
            // 缺字段与 JSON null 都不代表上游拒绝，与画像使用同一口径。
            query.push(" and prompt_guard_summary->'upstreamPolicy' is not null and prompt_guard_summary->'upstreamPolicy' <> 'null'::jsonb");
        } else {
            query
                .push(" and prompt_guard_summary->'upstreamPolicy'->>'code' = ")
                .push_bind(code.clone());
        }
    }
    if let Some(value) = &input.category {
        query.push(" and exists (select 1 from jsonb_array_elements(prompt_guard_summary->'categories') category where category->>'category' = ")
            .push_bind(value.clone()).push(")");
    }
    if let Some(value) = &input.origin {
        query.push(" and exists (select 1 from jsonb_array_elements(prompt_guard_summary->'hits') hit where hit->>'origin' = ")
            .push_bind(value.clone()).push(")");
    }
    if let Some(value) = &input.rule_id {
        query.push(" and exists (select 1 from jsonb_array_elements(prompt_guard_summary->'hits') hit where hit->>'ruleId' = ")
            .push_bind(value.clone()).push(")");
    }
    if let Some(min) = input.min_score {
        query
            .push(" and prompt_guard_decision_score >= ")
            .push_bind(i64::from(min));
    }
    if let Some(max) = input.max_score {
        query
            .push(" and prompt_guard_decision_score <= ")
            .push_bind(i64::from(max));
    }
}

pub(crate) async fn prompt_guard_record_page(
    connection: &mut PgConnection,
    input: PromptGuardQuery,
) -> StoreResult<gateway_admin::model::prompt_guard_records::PromptGuardRecordPage> {
    let mut query = QueryBuilder::<Postgres>::new(
        "with filtered as materialized (select id, started_at, guard_restricted",
    );
    filter(&mut query, &input);
    // 页内顺序由 page_ids 的序号决定，聚合时去掉序号，避免两处排序口径不一致。
    let order = order_by(&input);
    query.push("), page_ids as (select id, row_number() over (order by ").push(order).push(") as ord from filtered order by ").push(order).push(" limit ")
        .push_bind(i64::from(input.page_size)).push(" offset ").push_bind(i64::from(input.page - 1) * i64::from(input.page_size))
        .push("), page as (select o.id, o.started_at, o.client_api_key_ref, k.name as client_key_name, o.protocol, o.requested_model_id, o.outcome, o.prompt_guard_summary, o.guard_workflow, page_ids.ord from prompt_guard_record_workflow o join page_ids using(id) left join client_api_keys k on k.id=o.client_api_key_ref) select (select count(*) from filtered)::bigint as total, coalesce((select jsonb_agg(to_jsonb(page) - 'ord' order by ord) from page), '[]'::jsonb) as items");
    let row = query
        .build()
        .fetch_one(connection)
        .await
        .map_err(|source| postgres_unavailable("list guard record page", source))?;
    Ok(
        gateway_admin::model::prompt_guard_records::PromptGuardRecordPage {
            items: parse_records(get(&row, "items")?)?,
            total: to_u64(get(&row, "total")?)?,
            page: input.page,
            page_size: input.page_size,
        },
    )
}

fn parse_records(value: serde_json::Value) -> StoreResult<Vec<PromptGuardRecord>> {
    #[derive(serde::Deserialize)]
    struct Record {
        id: String,
        started_at: DateTime<Utc>,
        client_api_key_ref: String,
        client_key_name: Option<String>,
        protocol: Option<String>,
        requested_model_id: Option<String>,
        outcome: String,
        prompt_guard_summary: Option<gateway_core::engine::prompt_guard::PromptGuardAssessment>,
        guard_workflow: serde_json::Value,
    }
    let items: Vec<Record> =
        serde_json::from_value(value).map_err(|_| invalid("invalid prompt guard summary"))?;
    Ok(items
        .into_iter()
        .map(|r| PromptGuardRecord {
            request_id: r.id,
            started_at: r.started_at,
            client_key_id: r.client_api_key_ref,
            client_key_name: r.client_key_name,
            protocol: r.protocol,
            model: r.requested_model_id,
            outcome: r.outcome,
            assessment: r.prompt_guard_summary,
            workflow: r.guard_workflow,
        })
        .collect())
}

pub(crate) async fn prompt_guard_records(
    connection: &mut PgConnection,
    input: PromptGuardQuery,
    timezone: gateway_core::time::DeploymentTimeZone,
) -> StoreResult<PromptGuardPage> {
    // 一次数据库语句保证列表和计数来自同一快照；按根请求 ID 计数，重试不会重复。
    // 中间集只保留统计字段及图表需要的类别；完整命中摘要只为本页读取。
    // 原型的 24 个小时格包含当前未结束小时；按部署时区整点对齐，不从浏览器刷新分钟起算。
    // 类别聚合显式使用 categories.*，避免整行引用被外层同名 JSON 列捕获。
    let mut query =
        QueryBuilder::<Postgres>::new("with chart_window as (select date_trunc('hour', ");
    query.push_bind(input.end).push("::timestamptz, ").push_bind(timezone.name())
        .push(") - interval '23 hours' as start), filtered as materialized (select id, started_at, guard_needs_review, guard_processing_status, guard_event_id, guard_restricted, (prompt_guard_summary is not null) as recorded, prompt_guard_action, prompt_guard_mode, ")
        .push(SCAN_FAILURE)
        .push(" as scan_failed, ")
        .push(REVIEW_FAILURE)
        .push(" as review_failed, prompt_guard_summary->>'wouldAction' as would_action, (prompt_guard_summary->'upstreamPolicy' is not null and prompt_guard_summary->'upstreamPolicy' <> 'null'::jsonb) as upstream_rejected, prompt_guard_summary->'upstreamPolicy'->>'code' as upstream_policy_code, (prompt_guard_summary->>'localMs')::bigint as local_ms, prompt_guard_summary->'categories' as categories, case when prompt_guard_review_result is not null then greatest(0, (prompt_guard_summary->>'totalMs')::bigint - (prompt_guard_summary->>'localMs')::bigint) end as review_ms");
    filter(&mut query, &input);
    // 图表与列表、汇总在同一 SQL 快照内；类别按根请求去重，不能从当前页推算。
    query.push("), hour_counts as (select date_bin(interval '1 hour', started_at, (select start from chart_window)) as start, count(*) filter(where prompt_guard_action = 'allow')::bigint as allowed, count(*) filter(where prompt_guard_action = 'warn')::bigint as warned, count(*) filter(where prompt_guard_action = 'block')::bigint as blocked, count(*) filter(where prompt_guard_action is null or prompt_guard_action not in ('allow','warn','block'))::bigint as other from filtered where started_at >= (select start from chart_window) and ")
        .push_bind(input.include_charts)
        .push(" group by 1), hourly as (select series.start, coalesce(h.allowed, 0) as allowed, coalesce(h.warned, 0) as warned, coalesce(h.blocked, 0) as blocked, coalesce(h.other, 0) as other from generate_series(")
        .push("(select start from chart_window), ").push_bind(input.end).push(", interval '1 hour') as series(start) left join hour_counts h using(start) where ")
        .push_bind(input.include_charts)
        .push("), categories as (select category->>'category' as category, count(distinct f.id)::bigint as count from filtered f cross join lateral jsonb_array_elements(f.categories) category where ")
        .push_bind(input.include_charts)
        .push(" group by category->>'category'), page_ids as (select id, row_number() over (order by ").push(order_by(&input)).push(") as ord from filtered order by ").push(order_by(&input)).push(" limit ")
        .push_bind(i64::from(input.page_size)).push(" offset ")
        .push_bind(i64::from(input.page - 1) * i64::from(input.page_size))
        .push("), page as (select o.id, o.started_at, o.client_api_key_ref, k.name as client_key_name, o.protocol, o.requested_model_id, o.outcome, o.prompt_guard_summary, o.guard_workflow, page_ids.ord from prompt_guard_record_workflow o join page_ids using(id) left join client_api_keys k on k.id=o.client_api_key_ref) select count(*)::bigint as total,
            count(*) filter(where recorded)::bigint as recorded,
            count(*) filter(where not recorded)::bigint as missing,
            count(*) filter(where guard_needs_review and guard_processing_status='pending')::bigint as pending,
            count(distinct guard_event_id) filter(where guard_restricted)::bigint as active_restrictions,
            count(*) filter(where prompt_guard_action = 'allow')::bigint as allowed,
            count(*) filter(where prompt_guard_action = 'block')::bigint as blocked,
            count(*) filter(where prompt_guard_action = 'warn')::bigint as warned,
            count(*) filter(where upstream_policy_code = 'content_policy_violation')::bigint as content_rejected,
            count(*) filter(where upstream_policy_code = 'refusal')::bigint as refusals,
            avg(local_ms)::double precision as average_local_ms,
            count(*) filter(where prompt_guard_action = 'unavailable')::bigint as unavailable,
            count(*) filter(where prompt_guard_action = 'coverage_error')::bigint as coverage_error,
            count(*) filter(where scan_failed)::bigint as scan_failures,
            count(*) filter(where review_failed)::bigint as review_failures,
            count(*) filter(where prompt_guard_mode = 'observe')::bigint as observed,
            count(*) filter(where prompt_guard_mode = 'observe' and would_action in ('block', 'warn'))::bigint as observed_hits,
            avg(review_ms)::double precision as average_review_ms,
            count(*) filter(where prompt_guard_action = 'cancelled')::bigint as cancelled,
            count(*) filter(where prompt_guard_action = 'disabled')::bigint as disabled,
            count(*) filter(where upstream_rejected)::bigint as upstream_rejected,
            count(*) filter(where upstream_policy_code = 'cyber_policy')::bigint as cyber_policy,
            coalesce((select jsonb_agg(to_jsonb(page) - 'ord' order by ord) from page), '[]'::jsonb) as items,
            coalesce((select jsonb_agg(to_jsonb(hourly) order by start) from hourly), '[]'::jsonb) as hourly,
            coalesce((select jsonb_agg(to_jsonb(categories.*) order by count desc, category) from categories), '[]'::jsonb) as categories from filtered");
    let row = query
        .build()
        .fetch_one(connection)
        .await
        .map_err(|source| postgres_unavailable("list prompt guard records", source))?;
    let count = |name| -> StoreResult<u64> { to_u64(get(&row, name)?) };
    let summary = PromptGuardSummary {
        total: count("total")?,
        recorded: count("recorded")?,
        missing: count("missing")?,
        pending: count("pending")?,
        active_restrictions: count("active_restrictions")?,
        allowed: count("allowed")?,
        blocked: count("blocked")?,
        warned: count("warned")?,
        content_rejected: count("content_rejected")?,
        refusals: count("refusals")?,
        average_local_ms: get(&row, "average_local_ms")?,
        unavailable: count("unavailable")?,
        coverage_error: count("coverage_error")?,
        scan_failures: count("scan_failures")?,
        review_failures: count("review_failures")?,
        observed: count("observed")?,
        observed_hits: count("observed_hits")?,
        average_review_ms: get(&row, "average_review_ms")?,
        cancelled: count("cancelled")?,
        disabled: count("disabled")?,
        upstream_rejected: count("upstream_rejected")?,
        cyber_policy: count("cyber_policy")?,
    };
    Ok(PromptGuardPage {
        items: parse_records(get(&row, "items")?)?,
        summary,
        hourly: serde_json::from_value(get(&row, "hourly")?)
            .map_err(|_| invalid("invalid guard hourly aggregate"))?,
        categories: serde_json::from_value(get(&row, "categories")?)
            .map_err(|_| invalid("invalid guard category aggregate"))?,
        page: input.page,
        page_size: input.page_size,
    })
}
