<script setup lang="ts">
import { ArrowUpRight, Copy, Download, RefreshCw } from '@lucide/vue'
import { computed, shallowRef, watch } from 'vue'
import { useRouter } from 'vue-router'
import { UButton, UNotice } from '@/ui'
import RecordDialog from '@/patterns/RecordDialog.vue'
import PanelSection from '@/patterns/PanelSection.vue'
import DetailList from '@/patterns/DetailList.vue'
import RecordStats from '@/patterns/RecordStats.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import RequestBudgetSnapshot from './RequestBudgetSnapshot.vue'
import RequestFailure from './RequestFailure.vue'
import { diagnoseFailure } from './requestDiagnosis'
import { useUsageDetail } from './useUsageDetails'
import { getAccountDetail } from '@/api/modules/accounts'
import { getApiKey } from '@/api/modules/keys'
import { ApiError } from '@/api/request'
import AccountStatusBadge from '@/domain/account/AccountStatusBadge.vue'
import { keyAvailability } from '@/domain/key/keyAvailability'
import type { UsageListRecord, UsageRecordDetail } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { fmtDurationLong } from '@/utils/format'
import { formatDate, formatMoney, t } from '@/i18n'
import { accountPoolFailure, count, milliseconds, outboundLabel, outcomeLabel, outcomeTone, requestAccountLabel, requestEnumLabel, requestTimingRows } from './requestColumns'

/**
 * 请求详情：请求记录页、仪表盘与审查详情（叠加）共用。不分页签，区块顺序固定：
 * 失败原因 → 请求链路 → 耗时 → Token 与费用 → 限额快照 → 追踪信息；没有值的字段和区块不显示，翻条时结构不变。
 * 协议、认证方式、路由范围等内部字段不展示；诊断导出字段保持不变。
 */
const props = defineProps<{ row: UsageListRecord | null, index: number, total: number, navigationLoading?: boolean, navigationError?: string, top?: boolean }>()
const emit = defineEmits<{ close: [], prev: [], next: [], retryNavigation: [] }>()
const toast = useToast(), router = useRouter()
// 审查记录直接打开该请求的审查详情；后退回到当前请求页。
function go(path: string, id: string | null | undefined) { if (id) void router.push({ path, query: path === '/guard' ? { tab: 'records', record: id, at: data.value?.createdAt } : { q: id } }) }
// 详情按需读取，切换记录取消上一读取；历史上下文不以当前账号、价格或额度补造。
const recordId = computed(() => props.row?.id)
const { data: incoming, loading, pending, error: readError, refresh } = useUsageDetail(() => recordId.value)
// 翻条先读取目标详情，行、序号、标题和正文随同一个成功响应切换，失败时仍显示原记录。
const displayed = shallowRef<{ row: UsageListRecord, detail: UsageRecordDetail, index: number, total: number }>()
watch([incoming, () => props.row, () => props.index, () => props.total], ([detail, row, index, total]) => {
  if (!row) displayed.value = undefined
  else if (detail?.id === row.id) displayed.value = { row, detail, index, total }
})
const visibleRow = computed(() => displayed.value?.row ?? props.row)
const data = computed(() => displayed.value?.detail)
const error = computed(() => readError.value || (incoming.value && incoming.value.id !== recordId.value ? t('console.recordUnavailable') : ''))
const busy = computed(() => !!(props.navigationLoading || props.navigationError || pending.value || error.value))
// 同一请求的观测变化时绕过详情缓存；列表仅替换对象时不重复读取。
watch([recordId, () => {
  const row = props.row
  return row ? JSON.stringify([
    row.logicalOutcome, row.attemptCount, row.clientStatusCode, row.upstreamStatusCode,
    row.tokenDetails, row.billing, row.costSource, row.costAmount, row.costCurrency,
    row.latencyDetails, row.latencyMs, row.firstTokenLatencyMs,
  ]) : null
}], ([id], [previousId]) => { if (id && id === previousId) refresh() })
// 当前状态独立读取并明确标注；404 才表示资源已删除，不能用读取失败覆盖历史名称。
async function currentResource<T>(read: () => Promise<T>): Promise<T | null> {
  try { return await read() } catch (cause) { if (cause instanceof ApiError && cause.status === 404) return null; throw cause }
}
const { data: accountState, error: accountError, refresh: refreshAccount } = useRemoteData(signal => data.value?.accountId
  ? currentResource(async () => (await getAccountDetail({ accountId: data.value!.accountId! }, { signal, silent: true })).account.status) : Promise.resolve(undefined))
const { data: keyState, error: keyError, refresh: refreshKey } = useRemoteData(signal => data.value?.clientApiKeyId
  ? currentResource(async () => keyAvailability(await getApiKey(data.value!.clientApiKeyId!, { signal, silent: true }))) : Promise.resolve(undefined))

const billingFields = ['inputAmountDisplay', 'outputAmountDisplay', 'cacheReadAmountDisplay', 'cacheWriteAmountDisplay', 'standardAmountDisplay', 'totalAmountDisplay', 'inputPriceDisplay', 'outputPriceDisplay', 'cacheReadPriceDisplay', 'cacheWritePriceDisplay', 'serviceTierDisplay', 'multiplierDisplay'] as const
// 列表和详情可能在不同时间刷新，详情中的空状态码也属于本次观测。
const displayedStatus = computed(() => data.value ?? visibleRow.value)
const failed = computed(() => !!displayedStatus.value && ['failed', 'error', 'incomplete', 'cancelled'].includes(displayedStatus.value.logicalOutcome))
const poolFailure = computed(() => accountPoolFailure(data.value))
// 标题、建议与下一步按真实失败原因决定（见 requestDiagnosis），不再按“有账号跳账号、否则跳密钥”。
const diagnosis = computed(() => data.value && failed.value ? diagnoseFailure(data.value) : null)
const unassigned = computed(() => diagnosis.value?.category === 'poolQuota' || diagnosis.value?.category === 'poolUnavailable')
const failureNotes = computed(() => data.value ? [
  data.value.retryAfterMs !== null ? t(poolFailure.value ? 'console.requests.accountPool.estimatedRetryAfter' : 'console.requests.retryAfter') + ' ' + fmtDurationLong(data.value.retryAfterMs) : null,
  data.value.recovered ? t('console.requests.recovered') : null,
] : [])

const attemptContext = (index: number) => data.value?.executionContext?.attempts[index]
const lastOutbound = computed(() => data.value ? attemptContext(data.value.attemptCount)?.outbound : undefined)
// 请求链路：密钥与账号始终列出；其余只在有值或与默认不同时出现。
const chain = computed(() => {
  const d = data.value
  if (!d) return []
  const groups = Array.isArray(d.routingGroupNamesSnapshot) ? d.routingGroupNamesSnapshot.join(', ') : d.routingGroupNamesSnapshot
  const rows: { key: string, label: string, value?: string | null }[] = [
    { key: 'key', label: t('console.requests.dimensions.apiKey'), value: visibleRow.value?.clientApiKeyName ?? d.clientApiKeyId },
    // 账号池失败时没有分配账号，写明原因，与失败原因一致
    { key: 'account', label: t('console.requests.dimensions.account'), value: requestAccountLabel(d) ?? (unassigned.value ? t('console.requests.accountUnassigned') : null) },
  ]
  if (groups) rows.push({ key: 'groups', label: t('console.requests.fields.routingGroupNamesSnapshot'), value: groups })
  if (d.attemptCount > 1) rows.push({ key: 'retries', label: t('console.requests.v9f28a8874c'), value: String(d.attemptCount - 1) })
  if (lastOutbound.value) rows.push({ key: 'outbound', label: t('console.requests.history.outbound'), value: outboundLabel(lastOutbound.value) })
  if (d.upstreamModel && d.requestedModel && d.upstreamModel !== d.requestedModel) rows.push({ key: 'upstreamModel', label: t('console.requests.fields.upstreamModel'), value: t('console.requests.mappedFrom', { upstream: d.upstreamModel, requested: d.requestedModel }) })
  if (d.upstreamTransport && d.upstreamTransport !== d.clientTransport) rows.push({ key: 'upstreamTransport', label: t('console.requests.fields.upstreamTransport'), value: requestEnumLabel('transports', d.upstreamTransport) })
  if (d.reasoningEffort) rows.push({ key: 'reasoning', label: t('common.vc8c14507b2'), value: d.reasoningEffort })
  if (d.serviceTier) rows.push({ key: 'tier', label: t('console.requests.va99cd89883'), value: d.serviceTier })
  return rows
})
// 只有多次尝试时才逐次列出；单次尝试的结果已由请求链路与失败原因表达。
const showAttempts = computed(() => !!data.value && data.value.attempts.length > 1)
// 耗时只列已采集的阶段；一个都没有时整个区块不显示。
const timings = computed(() => data.value ? requestTimingRows(data.value, data.value.executionContext).filter(phase => phase.value != null) : [])
// Token 子项紧跟所属总数并缩进，已知零值保留，未知子项不补零。
const tokenRows = computed(() => {
  const k = data.value?.tokenDetails
  if (!k) return []
  type Field = 'inputTokens' | 'ordinaryInputTokens' | 'cachedInputTokens' | 'cacheWriteInputTokens' | 'imageInputTokens' | 'outputTokens' | 'reasoningOutputTokens' | 'imageOutputTokens' | 'totalTokens'
  const row = (field: Field, sub = false) => ({ field, sub, value: field === 'ordinaryInputTokens' ? data.value?.ordinaryInputTokens : k[field] })
  return [row('inputTokens'), row('ordinaryInputTokens', true), row('cachedInputTokens', true), row('cacheWriteInputTokens', true), row('imageInputTokens', true), row('outputTokens'), row('reasoningOutputTokens', true), row('imageOutputTokens', true), row('totalTokens')]
    .filter(item => item.value != null || item.field === 'cacheWriteInputTokens' && !!data.value?.cacheWriteDetails.length)
})
const costTotal = computed(() => data.value?.costs.length ? data.value.costs.map(cost => formatMoney(cost.estimatedAmount, cost.currency, 'exact')).join(' + ') : null)
const billingRows = computed(() => data.value?.billing ? billingFields.filter(field => data.value!.billing![field]).map(field => ({ field, value: data.value!.billing![field] })) : [])
// 追踪信息：向上游提工单或追查客户端时使用的标识，默认折叠，每项可复制。
const trace = computed(() => {
  const d = data.value
  if (!d) return []
  return ([
    ['requestId', d.requestId], ['responseId', d.responseId], ['upstreamRequestId', d.upstreamRequestId], ['route', d.route],
    ['clientIp', d.clientIp], ['userAgent', d.userAgent], ['accountId', d.accountId], ['accountEmail', d.accountEmail], ['clientApiKeyId', d.clientApiKeyId],
  ] as const).filter(([, value]) => value).map(([key, value]) => ({ label: t('console.requests.fields.' + key), value: String(value) }))
    .concat(d.executionContext?.configRevision != null ? [{ label: t('console.requests.history.configRevision'), value: String(d.executionContext.configRevision) }] : [])
})
const subtitle = computed(() => visibleRow.value ? [formatDate(visibleRow.value.createdAt), visibleRow.value.clientApiKeyName, data.value?.model, data.value ? requestEnumLabel('transports', data.value.clientTransport) : null].filter(Boolean).join(' · ') : '')
// 摘要条：用户打开详情最先要看的数字；未知保持「—」。
const stats = computed(() => data.value ? [
  { label: t('console.requests.metrics.latency'), value: milliseconds(data.value.latencyMs) },
  { label: t('console.requests.columns.firstText'), value: milliseconds(data.value.latencyDetails?.firstTextMs) },
  { label: t('common.vef899af5d2'), value: count(data.value.tokenDetails.inputTokens) + ' / ' + count(data.value.tokenDetails.outputTokens) },
  { label: t('console.requests.v698ae0907a'), value: count(data.value.tokenDetails.cachedInputTokens) },
  { label: t('console.dashboard.tabs.cost'), value: costTotal.value },
] : [])
async function copyId() {
  if (!visibleRow.value || busy.value) return
  try { await navigator.clipboard.writeText(data.value?.requestId ?? visibleRow.value.id); toast.push(t('console.requests.v7757903cd1'), 'success') }
  catch (cause) { toast.push(operationError(cause), 'danger') }
}
function downloadDiagnosis() {
  if (!data.value || busy.value) return
  const record = data.value
  // 诊断导出只使用公开事实白名单，排除 provider metadata、凭据及隐私映射。
  const payload = { requestId: record.requestId, createdAt: record.createdAt, provider: record.provider, model: record.model, clientTransport: record.clientTransport, upstreamTransport: record.upstreamTransport, logicalOutcome: record.logicalOutcome, clientStatusCode: record.clientStatusCode, upstreamStatusCode: record.upstreamStatusCode, errorOrigin: record.errorOrigin, errorKind: record.errorKind, errorCode: record.errorCode, message: record.message, tokenDetails: record.tokenDetails, latencyDetails: record.latencyDetails, costs: record.costs, costCoverage: record.costCoverage, billing: record.billing ? Object.fromEntries(billingFields.map(key => [key, record.billing![key]])) : null, attemptsComplete: record.attemptsComplete, attempts: record.attempts.map(attempt => ({ attemptIndex: attempt.attemptIndex, trigger: attempt.trigger, transport: attempt.transport, sendState: attempt.sendState, outcome: attempt.outcome, statusCode: attempt.statusCode, failureClass: attempt.failureClass, providerErrorCode: attempt.providerErrorCode, latencyMs: attempt.latencyMs, totalTokens: attempt.totalTokens, costEstimateStatus: attempt.costEstimateStatus, estimatedCostAmount: attempt.estimatedCostAmount, estimatedCostCurrency: attempt.estimatedCostCurrency })) }
  const url = URL.createObjectURL(new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' }))
  const anchor = document.createElement('a'); anchor.href = url; anchor.download = `request-${record.id}.json`; anchor.click(); URL.revokeObjectURL(url)
}
</script>

<template>
  <RecordDialog :open="!!row" :record-key="visibleRow?.id" :title="data?.requestId ?? visibleRow?.id ?? ''" :subtitle="subtitle" :index="displayed?.index ?? index" :total="displayed?.total ?? total" :busy="busy" :top="top" @close="emit('close')" @prev="emit('prev')" @next="emit('next')">
    <template #status><StatusText v-if="displayedStatus" :tone="outcomeTone(displayedStatus.logicalOutcome)" emphasis><span class="mono">{{ outcomeLabel(displayedStatus.logicalOutcome) }}<template v-if="displayedStatus.clientStatusCode != null"> · HTTP {{ displayedStatus.clientStatusCode }}</template></span></StatusText></template>
    <template #summary><RecordStats v-if="data" :items="stats" /></template>
    <template #navigationError>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-else-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    </template>
    <template #main>
      <p v-if="loading && !data" class="faint">{{ t('console.loading') }}</p>
      <div v-if="data" :key="data.id" class="rq" :inert="busy">
        <!-- ① 失败原因（仅失败时，置顶）：下一步写在提示内，只在有明确动作时出现 -->
        <PanelSection v-if="diagnosis" :title="t('console.requests.failureReason')">
          <RequestFailure :title="diagnosis.title" :hint="diagnosis.hint" :message="data.upstreamError?.message ?? data.message" :notes="failureNotes">
            <template v-if="diagnosis.action" #action><button type="button" class="rd__link" @click="router.push(diagnosis.action.to)">{{ diagnosis.action.label }} <ArrowUpRight :size="13" /></button></template>
          </RequestFailure>
        </PanelSection>

        <!-- ② 请求链路：密钥 → 账号，附当前状态；特殊情况（重试、映射、代理等）才出现 -->
        <PanelSection :title="t('console.requests.chain')">
          <DetailList :items="chain">
            <template #default="{ item, index: i }">
              <template v-if="item.key === 'key'">
                <span>{{ chain[i]?.value ?? '—' }}</span>
                <StatusText v-if="keyState" :tone="keyState.tone">{{ t('console.requests.resources.currentState', { state: keyState.label }) }}</StatusText>
                <span v-else-if="keyState === null" class="faint">{{ t('console.requests.resources.resourceDeleted') }}</span>
                <button v-if="data.clientApiKeyId" type="button" class="rd__go" :title="t('console.requests.resources.goResource')" @click="go('/keys', data.clientApiKeyId)"><ArrowUpRight :size="14" /></button>
              </template>
              <template v-else-if="item.key === 'account'">
                <span>{{ chain[i]?.value ?? '—' }}</span>
                <template v-if="accountState"><span class="faint">{{ t('console.requests.resources.currently') }}</span><AccountStatusBadge :status="accountState" /></template>
                <span v-else-if="accountState === null" class="faint">{{ t('console.requests.resources.resourceDeleted') }}</span>
                <button v-if="data.accountId" type="button" class="rd__go" :title="t('console.requests.resources.goResource')" @click="go('/accounts', data.accountId)"><ArrowUpRight :size="14" /></button>
              </template>
              <span v-else :class="{ mono: item.key === 'outbound' || item.key === 'upstreamModel' }">{{ chain[i]?.value }}</span>
            </template>
          </DetailList>
          <UNotice v-if="accountError || keyError" tone="warn" class="rq__gap">{{ t('console.requests.resources.resourceUnavailable') }} <UButton size="sm" @click="refreshAccount(); refreshKey()">{{ t('console.retry') }}</UButton></UNotice>
          <template v-if="showAttempts">
            <UNotice v-if="!data.attemptsComplete" tone="warn" class="rq__gap">{{ t('console.requests.attemptHint') }}</UNotice>
            <ol class="rd__tl"><li v-for="(attempt, i) in data.attempts" :key="attempt.id" :class="{ 'is-last': i === data.attempts.length - 1 }">
              <span class="rd__dot" :class="'is-' + outcomeTone(attempt.outcome)" />
              <div class="rd__tl-main"><span class="rd__tl-n">#{{ attempt.attemptIndex }}</span><span class="rd__tl-acc">{{ requestAccountLabel(attempt) ?? '—' }}</span><StatusText :tone="outcomeTone(attempt.outcome)">{{ outcomeLabel(attempt.outcome) }}<template v-if="attempt.statusCode != null"> · {{ attempt.statusCode }}</template></StatusText><span class="num rd__tl-ms">{{ milliseconds(attempt.latencyMs) }}</span></div>
              <p class="rd__tl-why" :title="attempt.failureClass ?? undefined">{{ requestEnumLabel('attemptTriggers', attempt.trigger) }}<template v-if="attempt.failureClass"> · {{ requestEnumLabel('failureKinds', attempt.failureClass) }}</template> {{ attempt.providerErrorCode ?? '' }}</p>
              <details class="rd__tl-more">
                <summary>{{ t('console.requests.attemptDetails') }}</summary>
                <dl class="rq__grid">
                  <div><dt>{{ t('console.requests.dimensions.model') }}</dt><dd class="mono">{{ attempt.model ?? '—' }}</dd></div>
                  <div><dt>{{ t('console.requests.fields.upstreamTransport') }}</dt><dd>{{ requestEnumLabel('transports', attempt.transport) }}</dd></div>
                  <div><dt>Token</dt><dd class="mono">{{ count(attempt.totalTokens) }}</dd></div>
                  <div><dt>{{ t('console.dashboard.tabs.cost') }}</dt><dd class="mono">{{ attempt.estimatedCostCurrency && attempt.estimatedCostAmount !== null ? formatMoney(attempt.estimatedCostAmount, attempt.estimatedCostCurrency, 'exact') : '—' }}</dd></div>
                  <div><dt>{{ t('console.requests.history.outbound') }}</dt><dd class="mono">{{ outboundLabel(attemptContext(attempt.attemptIndex)?.outbound) }}</dd></div>
                  <div><dt>{{ t('console.requests.timings.accountSelectionMs') }}</dt><dd class="num">{{ milliseconds(attemptContext(attempt.attemptIndex)?.accountSelectionMs) }}</dd></div>
                  <div><dt>{{ t('console.requests.timings.accountQueueWaitMs') }}</dt><dd class="num">{{ milliseconds(attemptContext(attempt.attemptIndex)?.accountQueueWaitMs) }}</dd></div>
                </dl>
              </details>
            </li></ol>
          </template>
        </PanelSection>

        <!-- ③ 耗时：只列已采集的阶段 -->
        <PanelSection v-if="timings.length" :title="t('console.requests.detailTabs.timing')">
          <div class="rq__pairs"><div v-for="phase in timings" :key="phase.key" class="rq__kv"><span>{{ phase.label }}</span><span class="num">{{ milliseconds(phase.value) }}</span></div></div>
        </PanelSection>

        <!-- ④ Token 与费用：单价与倍率收进计费明细 -->
        <PanelSection v-if="tokenRows.length || costTotal" :title="t('console.requests.tokensAndCost')">
          <div class="rq__cols">
            <div><template v-for="row in tokenRows" :key="row.field"><div class="rq__kv" :class="{ 'is-sub': row.sub }"><span>{{ t('console.requests.tokens.' + row.field) }}</span><span class="mono">{{ count(row.value) }}</span></div><template v-if="row.field === 'cacheWriteInputTokens'"><div v-for="bucket in data.cacheWriteDetails" :key="bucket.ttlSeconds" class="rq__kv is-sub"><span>{{ t('console.requests.cacheWriteTtl', { seconds: bucket.ttlSeconds }) }}</span><span class="mono">{{ count(bucket.inputTokens) }}</span></div></template></template></div>
            <div>
              <div class="rq__kv rq__total"><span>{{ t('console.dashboard.tabs.cost') }}</span><span class="mono">{{ costTotal ?? '—' }}</span></div>
              <p class="faint rq__foot">{{ t('console.requests.billingHint') }} {{ t('console.requests.coverage', { ...data.costCoverage }) }}</p>
              <details v-if="billingRows.length" class="rq__fold"><summary>{{ t('console.requests.billingDetails') }}</summary><div v-for="row in billingRows" :key="row.field" class="rq__kv"><span>{{ t('console.requests.billingFields.' + row.field) }}</span><span class="mono">{{ row.value }}</span></div></details>
            </div>
          </div>
        </PanelSection>

        <!-- ⑤ 请求开始时的限额用量 -->
        <details v-if="data.executionContext?.admission" class="rq__fold"><summary>{{ t('console.requests.history.budgetSnapshot') }}</summary><RequestBudgetSnapshot :admission="data.executionContext.admission" /></details>

        <!-- ⑥ 追踪信息：提工单或追查客户端时使用，默认折叠 -->
        <details v-if="trace.length" class="rq__fold">
          <summary>{{ t('console.requests.traceInfo') }}</summary>
          <DetailList :items="trace"><template #default="{ index: i }"><CopyText :text="trace[i]!.value" /></template></DetailList>
        </details>
      </div>
    </template>
    <template v-if="row" #footer>
      <!-- 查看类弹窗：工具按钮带图标靠左，按需出现的下载诊断放最后，避免其余按钮位置跳动；没有待完成操作，关闭为主按钮靠右。 -->
      <div class="rq__tools">
        <UButton :disabled="busy" @click="refresh"><template #icon><RefreshCw :size="14" /></template>{{ t('console.refresh') }}</UButton>
        <UButton :disabled="busy" @click="copyId"><template #icon><Copy :size="14" /></template>{{ t('console.requests.v15f1b62708') }}</UButton>
        <UButton v-if="failed" :disabled="busy || !data" @click="downloadDiagnosis"><template #icon><Download :size="14" /></template>{{ t('console.requests.vdd883ecf72') }}</UButton>
      </div>
      <UButton variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton>
    </template>
  </RecordDialog>
</template>

<style scoped>
.rq__tools { display: flex; flex-wrap: wrap; gap: var(--space-2); margin-right: auto; }
.rq { display: grid; gap: var(--space-5); align-content: start; min-width: 0; }
.rq__gap { margin-top: var(--space-3); }
.rq__cols { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-6); align-items: start; }
@container (max-width: 720px) { .rq__cols { grid-template-columns: minmax(0, 1fr); } }
.rq__pairs { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 var(--space-6); }
.rq__pairs .rq__kv { border-bottom: 1px solid var(--line); padding: 8px 0; }
/* 尝试的关键字段平铺：三列网格，标签在上、值在下 */
.rq__grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--space-2) var(--space-4); margin: var(--space-2) 0 0; padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); }
.rq__grid dt { font-size: var(--text-xs); color: var(--text-3); }
.rq__grid dd { margin: 2px 0 0; font-size: var(--text-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.rq__kv { display: flex; justify-content: space-between; gap: 12px; padding: 4px 0; font-size: var(--text-sm); }
.rq__kv.is-sub > :first-child { padding-left: 12px; color: var(--text-3); }
.rq__kv > :last-child { text-align: right; overflow-wrap: anywhere; }
.rq__total { font-weight: 600; }
.rq__foot { margin: var(--space-1) 0 0; font-size: var(--text-xs); }
/* 折叠区与审查详情的“核查历史 / 版本”同一样式 */
.rq__fold summary { cursor: pointer; color: var(--text-2); font-size: var(--fs-section); font-weight: var(--fw-title); }
.rq__fold[open] summary { margin-bottom: var(--space-2); }
.rq__cols .rq__fold summary { font-size: var(--text-sm); font-weight: 500; }
.rd__go { display: inline-grid; place-items: center; width: 22px; height: 22px; margin-left: 2px; padding: 0; border: 0; border-radius: var(--radius-sm); background: none; color: var(--accent-text); cursor: pointer; }
.rd__go:hover { background: var(--surface-hover); }
.rd__link { display: inline-flex; align-items: center; gap: 2px; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; font-weight: 600; cursor: pointer; }
.rd__link:hover { text-decoration: underline; }
/* 尝试时间线：左侧圆点 + 竖线，最后一次（即记录本身）加粗 */
.rd__tl { margin: var(--space-3) 0 0; padding: 0; list-style: none; display: grid; }
.rd__tl li { position: relative; padding: 0 0 var(--space-3) 20px; }
.rd__tl li:not(.is-last)::before { content: ''; position: absolute; left: 4px; top: 14px; bottom: 0; width: 2px; background: var(--line); }
.rd__dot { position: absolute; left: 0; top: 5px; width: 10px; height: 10px; border-radius: 50%; }
.rd__dot.is-ok { background: var(--ok-solid); }
.rd__dot.is-warn { background: var(--warn-solid); }
.rd__dot.is-danger { background: var(--danger-solid); }
.rd__dot.is-neutral { background: var(--text-3); }
.rd__dot.is-info { background: var(--info-solid); }
.rd__tl-main { display: flex; align-items: center; gap: var(--space-2); min-height: 20px; font-size: var(--text-sm); }
.rd__tl-n { color: var(--text-2); }
.rd__tl-acc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
.is-last .rd__tl-acc { font-weight: 600; }
.rd__tl-ms { margin-left: auto; }
.rd__tl-why { margin: 2px 0 0; font-size: var(--text-xs); color: var(--text-2); }
.rd__tl-more summary { cursor: pointer; margin-top: var(--space-1); font-size: var(--text-xs); color: var(--text-3); }
</style>
