//! 独立于业务请求的诊断历史。计划、摘要和逐题证据共用一个级联删除根。
use gateway_admin::{
    model::AdminError,
    quality::{History, HistoryPage, Item, Past, Plan, QualityStore, Run, Task},
};
use sqlx::{PgPool, types::Json};

pub(crate) struct PgQuality(pub PgPool);
fn storage(error: sqlx::Error) -> AdminError {
    if error
        .as_database_error()
        .is_some_and(|e| e.is_unique_violation())
    {
        return AdminError::conflict("账号已有检测任务");
    }
    AdminError::unavailable("质量检测记录暂不可用").with_source(error)
}
fn summary(run: &Run) -> Json<&Run> {
    Json(run)
}

#[async_trait::async_trait]
impl QualityStore for PgQuality {
    async fn interrupt(&self) -> Result<(), AdminError> {
        // 不重投任何旧任务。已完成的账号和题目原样保留，尚未收到响应的请求可能已经扣费。
        let mut tx = self.0.begin().await.map_err(storage)?;
        for sql in [
            "update quality_check_items i set evidence=evidence||'{\"status\":\"interrupted\"}' from quality_check_runs r
             where r.status='running' and i.run_id=r.id and i.evidence->>'status' in ('running','waiting')",
            "update quality_check_runs set status='interrupted', summary=summary||jsonb_build_object('status','interrupted','finishedAt',now()) where status in ('queued','running')",
            "update quality_check_tasks set status='interrupted' where status='running'",
        ] {
            sqlx::query(sql).execute(&mut *tx).await.map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }
    async fn create(&self, task: &Task) -> Result<bool, AdminError> {
        let mut tx = self.0.begin().await.map_err(storage)?;
        let row=sqlx::query("insert into quality_check_tasks(id,plan,status) values($1,$2,$3) on conflict(id) do nothing")
            .bind(&task.plan.submission_id).bind(Json(&task.plan)).bind(&task.status).execute(&mut *tx).await.map_err(storage)?;
        if row.rows_affected() == 0 {
            return Ok(false);
        }
        for run in &task.runs {
            sqlx::query("insert into quality_check_runs(id,task_id,account_id,created_at,status,summary) values($1,$2,$3,$4,$5,$6)")
                .bind(&run.id).bind(&run.task_id).bind(&run.account_id).bind(run.created_at).bind(&run.status).bind(summary(run))
                .execute(&mut *tx).await.map_err(storage)?;
        }
        tx.commit().await.map_err(storage)?;
        Ok(true)
    }
    async fn task(&self, id: &str, run_id: Option<&str>) -> Result<Option<Task>, AdminError> {
        let Some((Json(plan), status)) = sqlx::query_as::<_, (Json<Plan>, String)>(
            "select plan,status from quality_check_tasks where id=$1",
        )
        .bind(id)
        .fetch_optional(&self.0)
        .await
        .map_err(storage)?
        else {
            return Ok(None);
        };
        let runs = sqlx::query_scalar::<_, Json<Run>>(
            "select case when id=$2 then summary else summary-'fingerprint' end
             from quality_check_runs where task_id=$1 order by created_at,id",
        )
        .bind(id)
        .bind(run_id)
        .fetch_all(&self.0)
        .await
        .map_err(storage)?
        .into_iter()
        .map(|v| v.0)
        .collect::<Vec<_>>();
        let items = if let Some(selected) = run_id {
            if !runs.iter().any(|r| r.id == selected) {
                return Err(AdminError::not_found("检测账号不存在"));
            }
            sqlx::query_as::<_, (Json<Item>, bool)>(
                "select evidence, evidence ? 'encodedAnswer' from quality_check_items where run_id=$1 order by ordinal",
            )
            .bind(selected)
            .fetch_all(&self.0)
            .await
            .map_err(storage)?
            .into_iter()
            .map(|(Json(mut item), encoded)| {
                if encoded {
                    item.answer = serde_json::from_str(&item.answer)
                        .map_err(|_| AdminError::internal("检测回答编码无效"))?;
                }
                Ok(item)
            })
            .collect::<Result<Vec<_>, AdminError>>()?
        } else {
            vec![]
        };
        Ok(Some(Task {
            plan,
            status,
            runs,
            run_id: run_id.map(str::to_owned),
            items,
        }))
    }
    async fn history(&self, q: History) -> Result<HistoryPage, AdminError> {
        // 先按账号、公开/实际模型和项目取最新，再筛结论；统计与分页在同一快照完成。
        let result=sqlx::query_scalar::<_,Json<HistoryPage>>(
            "with ranked as (
                select id,created_at,summary,status,row_number() over (
                    partition by account_id, summary->>'provider',summary->>'model',summary->>'upstreamModel',summary->>'module',summary->>'prompt'
                    order by created_at desc,id desc) as pos
                from quality_check_runs
                where ($1::text is null or account_id=$1) and ($2::text is null or summary->>'provider'=$2) and ($9::text is null or summary->>'module'=$9)
                    and (not $3 or status in ('running','queued')) and created_at>=now()-interval '30 days'
             ), candidates as (
                select id,created_at,summary-'fingerprint' as row_data,case when status in ('queued','running','interrupted','cancelled')
                    then status else summary->>'verdict' end as verdict
                from ranked where (not $4 or pos=1) and ($5::text is null or
                    strpos(lower(concat_ws(' ',summary->>'accountName',summary->>'accountId',summary->>'model',summary->>'upstreamModel',
                        summary->'outcome'->>'prediction',summary->>'prompt')),lower($5))>0)
             ), matches as (select * from candidates where $6::text is null or verdict=any(string_to_array($6,',')))
             select jsonb_build_object(
                 'summary',(select jsonb_build_object('stable',count(*) filter(where verdict='stable'),
                     'drawn',count(*) filter(where verdict='drawn'),
                     'retest',count(*) filter(where verdict='retest'),'baseline',count(*) filter(where verdict='baseline'),
                     'unknown',count(*) filter(where verdict='unknown'),'failed',count(*) filter(where verdict='failed'),
                     'interrupted',count(*) filter(where verdict='interrupted'),
                     'running',count(*) filter(where verdict='running'),'queued',count(*) filter(where verdict='queued')) from candidates),
                 'total',(select count(*) from matches),
                 'items',coalesce((select jsonb_agg(row_data order by created_at desc,id desc) from
                  (select * from matches order by created_at desc,id desc limit $7 offset $8) page),'[]'::jsonb))")
            .bind(q.account_id).bind(q.provider).bind(q.active.unwrap_or_default())
            .bind(q.latest.unwrap_or_default()).bind(q.search).bind(q.verdict)
            .bind(i64::from(q.limit.unwrap_or(50).clamp(1,100))).bind(i64::from(q.offset.unwrap_or_default())).bind(q.module)
            .fetch_one(&self.0).await.map_err(storage)?;
        Ok(result.0)
    }
    async fn past(&self, run: &Run) -> Result<Past, AdminError> {
        // 题量只区分推理测试。重复作答的成绩不计入参考，但要先在全部同条件记录中判断是否重复。
        let past = sqlx::query_scalar::<_, Json<Past>>(
            "with cohort as (
                select id,created_at,summary from quality_check_runs
                where account_id=$1 and status='completed' and id<>$2 and created_at<$3
                    and created_at>=$3::timestamptz-interval '30 days'
                    and summary->>'upstreamModel'=$4 and summary->>'provider'=$5 and summary->>'model'=$6
                    and (summary->>'effort') is not distinct from $7::text and summary->>'version'=$8
                    and summary->>'module'=$9 and ($9<>'ccfingerprint' or summary->'level'=$10)
                    and summary->'outcome'->'total'=summary->'outcome'->'valid'
             ), recent as (
                select * from cohort where not (summary->>'repeat')::boolean order by created_at desc,id desc limit 5)
             select jsonb_build_object(
                'repeated',exists(select from cohort where summary->'seed'=$11),
                'scores',coalesce((select jsonb_agg(jsonb_build_object('runId',id,'correct',summary->'outcome'->'correct','at',created_at)
                    order by created_at desc,id desc) from recent),'[]'::jsonb))")
            .bind(&run.account_id).bind(&run.id).bind(run.created_at).bind(&run.upstream_model)
            .bind(&run.provider).bind(&run.model).bind(&run.effort).bind(&run.version).bind(&run.module)
            .bind(Json(run.level)).bind(Json(run.seed)).fetch_one(&self.0).await.map_err(storage)?;
        Ok(past.0)
    }
    async fn save_run(&self, run: &Run) -> Result<(), AdminError> {
        sqlx::query("update quality_check_runs set status=$2,summary=$3 where id=$1")
            .bind(&run.id)
            .bind(&run.status)
            .bind(summary(run))
            .execute(&self.0)
            .await
            .map_err(storage)?;
        Ok(())
    }
    async fn save_item(&self, run_id: &str, item: &Item) -> Result<(), AdminError> {
        let query = sqlx::query(
            "insert into quality_check_items(run_id,ordinal,evidence) values($1,$2,$3)
            on conflict(run_id,ordinal) do update set evidence=excluded.evidence",
        )
        .bind(run_id)
        .bind(item.index as i32);
        // PostgreSQL jsonb 不能表示 NUL。只在遇到该字符时为回答多编码一层，保留原文和中断状态。
        let query = if item.answer.contains('\0') {
            let mut evidence = serde_json::json!(item);
            evidence["answer"] = serde_json::Value::String(evidence["answer"].to_string());
            evidence["encodedAnswer"] = true.into();
            query.bind(Json(evidence))
        } else {
            query.bind(Json(item))
        };
        query.execute(&self.0).await.map_err(storage)?;
        Ok(())
    }
    async fn finish(&self, id: &str, status: &str) -> Result<String, AdminError> {
        let mut tx = self.0.begin().await.map_err(storage)?;
        // 单题写入或任务协程失败时也必须收敛，防止明细永久停在“检测中”。
        sqlx::query("update quality_check_items i set evidence=evidence||jsonb_build_object('status',$2::text)
            from quality_check_runs r where r.task_id=$1 and r.id=i.run_id and i.evidence->>'status' in ('running','waiting')")
            .bind(id).bind(status).execute(&mut *tx).await.map_err(storage)?;
        sqlx::query("update quality_check_runs set status=$2,summary=summary||jsonb_build_object('status',$2::text,'finishedAt',now()) where task_id=$1 and status in ('queued','running')")
            .bind(id).bind(status).execute(&mut *tx).await.map_err(storage)?;
        let terminal=sqlx::query_scalar::<_,String>("update quality_check_tasks set status=case when status<>'running' then status when $2::text='completed'
             and not exists(select 1 from quality_check_runs where task_id=$1 and status='completed')
             then 'failed' else $2::text end where id=$1 returning status")
            .bind(id)
            .bind(status)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(terminal)
    }
}
