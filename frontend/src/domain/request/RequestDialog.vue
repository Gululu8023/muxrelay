<script setup lang="ts">
import { ArrowUpRight, Copy, Download } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { UButton, UNotice, USwitch, UTabs, UValue } from '@/ui'
import RecordDialog from '@/patterns/RecordDialog.vue'
import PanelSection from '@/patterns/PanelSection.vue'
import DetailList from '@/patterns/DetailList.vue'
import RecordStats from '@/patterns/RecordStats.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import RequestBudgetSnapshot from './RequestBudgetSnapshot.vue'
import { useUsageDetail } from './useUsageDetails'
import { getAccountDetail } from '@/api/modules/accounts'
import { getApiKey } from '@/api/modules/keys'
import { ApiError } from '@/api/request'
import AccountStatusBadge from '@/domain/account/AccountStatusBadge.vue'
import { keyAvailability } from '@/domain/key/keyAvailability'
import type { UsageListRecord } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { formatDate, formatMoney, t } from '@/i18n'
import { accountPoolFailure, accountPoolHint, count, milliseconds, outboundLabel, outcomeLabel, outcomeTone, requestEnumLabel, requestTimingRows } from './requestColumns'

const props = defineProps<{ row: UsageListRecord | null, index: number, total: number, navigationLoading?: boolean, navigationError?: string }>()
const emit = defineEmits<{ close: [], prev: [], next: [], retryNavigation: [] }>()
const toast = useToast(), router = useRouter()
function go(path: string, id: string | null | undefined) { if (id) void router.push({ path, query: { q: id, ...(path === '/guard' ? { tab: 'records', at: data.value?.createdAt } : {}) } }) }
// 详情按需读取，切换记录取消上一读取；历史上下文不以当前账号、价格或额度补造。
const recordId = computed(() => props.row?.id)
const { data, loading, pending, error, refresh } = useUsageDetail(() => recordId.value)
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
const identityFields = ['requestId', 'clientApiKeyId', 'provider', 'authenticationKind', 'accountId', 'accountName', 'accountEmail', 'route', 'protocol', 'requestedModel', 'upstreamModel', 'serviceTier', 'clientTransport', 'upstreamTransport', 'clientIp', 'userAgent', 'responseId', 'upstreamRequestId', 'routingScope', 'routingGroupNamesSnapshot'] as const
const facts = computed(() => identityFields.map(key => ({ label: t('console.requests.fields.' + key), value: key === 'clientTransport' || key === 'upstreamTransport' ? requestEnumLabel('transports', data.value?.[key]) : data.value?.[key] })))
// 子项紧跟所属总数并缩进（不再用「其中」前缀）：缓存读写、图片输入属于输入，推理、图片输出属于输出
const tokens = ['inputTokens', 'cachedInputTokens', 'cacheWriteInputTokens', 'imageInputTokens', 'outputTokens', 'reasoningOutputTokens', 'imageOutputTokens', 'totalTokens'] as const
const TOKEN_SUBS = new Set<string>(['cachedInputTokens', 'cacheWriteInputTokens', 'imageInputTokens', 'reasoningOutputTokens', 'imageOutputTokens'])
const timings = computed(() => data.value ? requestTimingRows(data.value, data.value.executionContext) : [])
const attemptContext = (index: number) => data.value?.executionContext?.attempts[index]
const billingFields = ['inputAmountDisplay', 'outputAmountDisplay', 'cacheReadAmountDisplay', 'cacheWriteAmountDisplay', 'standardAmountDisplay', 'totalAmountDisplay', 'inputPriceDisplay', 'outputPriceDisplay', 'cacheReadPriceDisplay', 'cacheWritePriceDisplay', 'serviceTierDisplay', 'multiplierDisplay'] as const
const failed = computed(() => !!props.row && ['failed', 'error', 'incomplete', 'cancelled'].includes(props.row.logicalOutcome))
const statusCode = computed(() => data.value?.clientStatusCode ?? props.row?.clientStatusCode ?? null)
const poolFailure = computed(() => accountPoolFailure(data.value))
const errorTitle = computed(() => poolFailure.value ? t('console.requests.accountPool.' + poolFailure.value + 'Title') : `${statusCode.value ?? '—'} · ${requestEnumLabel('origins', data.value?.errorOrigin)}`)
const context = computed(() => [
  { label: t('console.requests.dimensions.account'), value: data.value?.accountName ?? data.value?.accountEmail ?? data.value?.accountId ?? (poolFailure.value ? t('console.requests.accountPool.unavailableTitle') : null), path: '/accounts', id: data.value?.accountId },
  { label: t('console.requests.dimensions.apiKey'), value: props.row?.clientApiKeyName ?? data.value?.clientApiKeyId, path: '/keys', id: data.value?.clientApiKeyId },
  { label: t('console.requests.history.outboundLastAttempt'), value: data.value && attemptContext(data.value.attemptCount)?.outbound ? outboundLabel(attemptContext(data.value.attemptCount)?.outbound) : null, path: null, id: null },
  { label: t('console.requests.history.configRevision'), value: data.value?.executionContext?.configRevision?.toString(), path: null, id: null },
])
// 侧栏只放请求参数；结果与状态码在标题，模型与传输在副标题，不重复列出。
const requestFacts = computed(() => [
  { label: t('console.requests.fields.provider'), value: data.value?.provider }, { label: t('common.vc8c14507b2'), value: data.value?.reasoningEffort },
  { label: t('console.requests.va99cd89883'), value: data.value?.serviceTier }, { label: t('console.requests.v9f28a8874c'), value: data.value ? Math.max(0, data.value.attemptCount - 1) : null },
])
// 详情按主题分页：概览（错误、关联对象、请求参数）/ 上游尝试 / 耗时 / 计费 / 全部字段。
// 翻上一条/下一条时保留当前标签，便于横向对比；重新打开弹窗时回到概览。
type DetailTab = 'overview' | 'attempts' | 'timing' | 'billing' | 'fields'
const tab = ref<DetailTab>('overview')
watch(() => !!props.row, open => { if (open) tab.value = 'overview' })
const tabs = computed(() => (['overview', 'attempts', 'timing', 'billing', 'fields'] as const).map(value => ({ value, label: t('console.requests.detailTabs.' + value), count: value === 'attempts' ? data.value?.attemptCount : undefined })))
// 耗时页默认只列已采集的阶段，未采集项（大量「—」）按需显示。
const showUnrecorded = ref(false)
const visibleTimings = computed(() => showUnrecorded.value ? timings.value : timings.value.filter(phase => phase.value != null))
// 全部字段分两列显示，减半高度。
const factColumns = computed(() => { const half = Math.ceil(facts.value.length / 2); return [facts.value.slice(0, half), facts.value.slice(half)] })
const subtitle = computed(() => props.row ? [formatDate(props.row.createdAt), data.value?.model, data.value ? requestEnumLabel('transports', data.value.clientTransport) : null].filter(Boolean).join(' · ') : '')
// 摘要条：用户打开详情最先要看的数字；未知保持「—」。
const stats = computed(() => data.value ? [
  { label: t('console.requests.metrics.latency'), value: milliseconds(data.value.latencyMs) },
  { label: t('console.requests.columns.firstToken'), value: milliseconds(data.value.firstTokenLatencyMs) },
  { label: t('common.vef899af5d2'), value: count(data.value.tokenDetails.inputTokens) + ' / ' + count(data.value.tokenDetails.outputTokens) },
  { label: t('console.requests.v698ae0907a'), value: count(data.value.tokenDetails.cachedInputTokens) },
  { label: t('console.dashboard.tabs.cost'), value: data.value.costs.length ? data.value.costs.map(cost => formatMoney(cost.estimatedAmount, cost.currency, 'exact')).join(' + ') : null },
] : [])
const nextStep = computed(() => {
  if (!data.value || !failed.value) return ''
  const poolHint = accountPoolHint(data.value)
  if (poolHint) return poolHint
  if (data.value.errorOrigin === 'connection') return t('console.requests.v53084c6a2e')
  if (data.value.errorOrigin === 'upstream') return t('console.requests.vdff4925cc3')
  if (data.value.errorOrigin === 'proxy') return t('console.requests.v01e4fd6c72')
  return t('console.requests.v200f7ef243')
})
function display(value: unknown) { return value == null ? '—' : Array.isArray(value) ? value.join(', ') : String(value) }
async function copyId() {
  if (!props.row) return
  try { await navigator.clipboard.writeText(data.value?.requestId ?? props.row.id); toast.push(t('console.requests.v7757903cd1'), 'success') }
  catch (cause) { toast.push(operationError(cause), 'danger') }
}
function downloadDiagnosis() {
  if (!data.value) return
  const record = data.value
  // 诊断导出只使用公开事实白名单，排除 provider metadata、凭据及隐私映射。
  const payload = { requestId: record.requestId, createdAt: record.createdAt, provider: record.provider, model: record.model, clientTransport: record.clientTransport, upstreamTransport: record.upstreamTransport, logicalOutcome: record.logicalOutcome, clientStatusCode: record.clientStatusCode, upstreamStatusCode: record.upstreamStatusCode, errorOrigin: record.errorOrigin, errorKind: record.errorKind, errorCode: record.errorCode, message: record.message, tokenDetails: record.tokenDetails, latencyDetails: record.latencyDetails, costs: record.costs, costCoverage: record.costCoverage, billing: record.billing ? Object.fromEntries(billingFields.map(key => [key, record.billing![key]])) : null, attemptsComplete: record.attemptsComplete, attempts: record.attempts.map(attempt => ({ attemptIndex: attempt.attemptIndex, trigger: attempt.trigger, transport: attempt.transport, sendState: attempt.sendState, outcome: attempt.outcome, statusCode: attempt.statusCode, failureClass: attempt.failureClass, providerErrorCode: attempt.providerErrorCode, latencyMs: attempt.latencyMs, totalTokens: attempt.totalTokens, costEstimateStatus: attempt.costEstimateStatus, estimatedCostAmount: attempt.estimatedCostAmount, estimatedCostCurrency: attempt.estimatedCostCurrency })) }
  const url = URL.createObjectURL(new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' }))
  const anchor = document.createElement('a'); anchor.href = url; anchor.download = `request-${record.id}.json`; anchor.click(); URL.revokeObjectURL(url)
}
</script>

<template>
  <RecordDialog :open="!!row" :title="data?.requestId ?? row?.id ?? ''" :subtitle="subtitle" :index="index" :total="total" :busy="navigationLoading" @close="emit('close')" @prev="emit('prev')" @next="emit('next')">
    <template #status><StatusText v-if="row" :tone="outcomeTone(row.logicalOutcome)" emphasis><span class="mono">{{ outcomeLabel(data?.logicalOutcome ?? row.logicalOutcome) }}<template v-if="statusCode != null"> · HTTP {{ statusCode }}</template></span></StatusText></template>
    <template #summary><RecordStats v-if="data" :items="stats" /></template>
    <template #tabs><UTabs v-if="data" v-model="tab" :items="tabs" /></template>
    <template #main>
      <p v-if="loading" class="faint">{{ t('console.loading') }}</p>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
      <template v-if="data">
        <!-- 概览：失败时错误诊断置顶；关联对象与请求参数左右两列，行数相近、天然等高 -->
        <template v-if="tab === 'overview'">
          <PanelSection v-if="failed" :title="t('console.requests.veff520e0bf')"><UNotice tone="danger" :title="errorTitle">{{ nextStep }}</UNotice><pre class="rq__code mono">{{ data.upstreamError?.message ?? data.message }}</pre><p v-if="data.retryAfterMs !== null" class="faint">{{ t(poolFailure ? 'console.requests.accountPool.estimatedRetryAfter' : 'console.requests.retryAfter') }} {{ milliseconds(data.retryAfterMs) }}</p><p v-if="data.recovered" class="faint">{{ t('console.requests.recovered') }}</p><div class="rd__next"><UButton v-if="data.errorKind === 'policy_denied' || data.errorKind === 'request_policy_denied'" size="sm" @click="go('/guard', data.requestId)">{{ t('console.guard.tabs.records') }} <ArrowUpRight :size="14" /></UButton><UButton v-if="data.accountId" size="sm" @click="go('/accounts', data.accountId)">{{ t('console.account.title') }} <ArrowUpRight :size="14" /></UButton><UButton v-else-if="data.clientApiKeyId" size="sm" @click="go('/keys', data.clientApiKeyId)">{{ t('console.nav.keys') }} <ArrowUpRight :size="14" /></UButton></div></PanelSection>
          <div class="rq__cols">
            <PanelSection :title="t('console.requests.v3baa6c1086')"><DetailList :items="context"><template #default="{ index: i }"><template v-if="context[i]?.value"><CopyText :text="context[i]!.value!" :title="i === 3 ? t('console.requests.history.configRevisionHint') : undefined" /><template v-if="i === 0 && accountState"><span class="faint">{{ t('console.requests.resources.currently') }}</span><AccountStatusBadge :status="accountState" /></template><StatusText v-else-if="i === 1 && keyState" :tone="keyState.tone">{{ t('console.requests.resources.currently') }} {{ keyState.label }}</StatusText><span v-else-if="(i === 0 && accountState === null) || (i === 1 && keyState === null)" class="faint">{{ t('console.requests.resources.resourceDeleted') }}</span><button v-if="context[i]?.path && context[i]?.id" type="button" class="rd__go" :title="t('console.requests.resources.goResource')" @click="go(context[i]!.path!, context[i]!.id)"><ArrowUpRight :size="14" /></button></template><UValue v-else :value="null" :unknown-hint="i > 1 ? t('console.requests.history.notRecorded') : t('console.requests.vd33ef932fb')" /></template></DetailList><UNotice v-if="accountError || keyError" tone="warn">{{ t('console.requests.resources.resourceUnavailable') }} <UButton size="sm" @click="refreshAccount(); refreshKey()">{{ t('console.retry') }}</UButton></UNotice><details class="rq__more"><summary>{{ t('console.requests.history.budgetSnapshot') }}</summary><RequestBudgetSnapshot :admission="data.executionContext?.admission" /></details></PanelSection>
            <PanelSection :title="t('console.dashboard.tabs.requests')"><DetailList :items="requestFacts"><template #default="{ index: i }"><ProviderMark v-if="i === 0" :provider="data.provider ?? 'unknown'" /><UValue v-else :value="requestFacts[i]?.value ?? null" /></template></DetailList></PanelSection>
          </div>
        </template>
        <!-- 上游尝试：每次尝试一行，关键字段平铺，不再逐层折叠 -->
        <template v-else-if="tab === 'attempts'">
          <UNotice v-if="!data.attemptsComplete" tone="warn">{{ t('console.requests.attemptHint') }}</UNotice>
          <ol class="rd__tl"><li v-for="(attempt, i) in data.attempts" :key="attempt.id" :class="{ 'is-last': i === data.attempts.length - 1 }">
            <span class="rd__dot" :class="'is-' + outcomeTone(attempt.outcome)" />
            <div class="rd__tl-main"><span class="rd__tl-n">#{{ attempt.attemptIndex }}</span><span class="rd__tl-acc">{{ attempt.accountName ?? attempt.accountId ?? '—' }}</span><span class="rd__chip">{{ requestEnumLabel('transports', attempt.transport) }}</span><StatusText :tone="outcomeTone(attempt.outcome)">{{ outcomeLabel(attempt.outcome) }}<template v-if="attempt.statusCode != null"> · {{ attempt.statusCode }}</template></StatusText><span class="num rd__tl-ms">{{ milliseconds(attempt.latencyMs) }}</span></div>
            <p class="rd__tl-why" :title="attempt.failureClass ?? undefined">{{ requestEnumLabel('attemptTriggers', attempt.trigger) }}<template v-if="attempt.failureClass"> · {{ requestEnumLabel('failureKinds', attempt.failureClass) }}</template> {{ attempt.providerErrorCode ?? '' }}</p>
            <dl class="rq__grid">
              <div><dt>{{ t('console.requests.dimensions.model') }}</dt><dd class="mono">{{ attempt.model ?? '—' }}</dd></div>
              <div><dt>Token</dt><dd class="mono">{{ count(attempt.totalTokens) }}</dd></div>
              <div><dt>{{ t('console.dashboard.tabs.cost') }}</dt><dd class="mono">{{ attempt.estimatedCostCurrency && attempt.estimatedCostAmount !== null ? formatMoney(attempt.estimatedCostAmount, attempt.estimatedCostCurrency, 'exact') : '—' }}</dd></div>
              <div><dt>{{ t('console.requests.history.outbound') }}</dt><dd class="mono">{{ outboundLabel(attemptContext(attempt.attemptIndex)?.outbound) }}</dd></div>
              <div><dt>{{ t('console.requests.timings.accountSelectionMs') }}</dt><dd class="num">{{ milliseconds(attemptContext(attempt.attemptIndex)?.accountSelectionMs) }}</dd></div>
              <div><dt>{{ t('console.requests.timings.accountQueueWaitMs') }}</dt><dd class="num">{{ milliseconds(attemptContext(attempt.attemptIndex)?.accountQueueWaitMs) }}</dd></div>
            </dl>
          </li></ol>
        </template>
        <!-- 耗时：两列排布；默认隐藏未采集阶段 -->
        <template v-else-if="tab === 'timing'">
          <div class="rq__bar"><p class="faint">{{ t('console.requests.phaseCoverage') }}</p><USwitch v-model="showUnrecorded" :label="t('console.requests.showUnrecorded')" /><span class="faint">{{ t('console.requests.showUnrecorded') }}</span></div>
          <div class="rq__pairs"><div v-for="phase in visibleTimings" :key="phase.key" class="rq__kv"><span>{{ phase.label }}</span><span class="num" :title="phase.value == null ? t('console.requests.history.notRecorded') : undefined">{{ milliseconds(phase.value) }}</span></div></div>
          <p v-if="!visibleTimings.length" class="faint">{{ t('console.requests.history.notRecorded') }}</p>
        </template>
        <!-- 计费：Token 明细与计费字段左右两列 -->
        <template v-else-if="tab === 'billing'">
          <p class="faint">{{ t('console.requests.billingHint') }} {{ t('console.requests.coverage', { ...data.costCoverage }) }}</p>
          <div class="rq__cols">
            <PanelSection title="Token"><div v-for="field in tokens" :key="field" class="rq__kv" :class="{ 'is-sub': TOKEN_SUBS.has(field) }"><span>{{ t('console.requests.tokens.' + field) }}</span><span class="mono">{{ count(data.tokenDetails[field]) }}</span></div></PanelSection>
            <PanelSection :title="t('console.dashboard.tabs.cost')"><template v-if="data.billing"><div v-for="field in billingFields" :key="field" class="rq__kv"><span>{{ t('console.requests.billingFields.' + field) }}</span><span class="mono">{{ data.billing[field] }}</span></div></template><UValue v-else :value="null" /></PanelSection>
          </div>
        </template>
        <!-- 全部字段：两列键值，每个值可复制 -->
        <div v-else class="rq__cols">
          <DetailList v-for="(column, c) in factColumns" :key="c" :items="column"><template #default="{ index: i }"><CopyText :text="display(column[i]?.value)" /></template></DetailList>
        </div>
      </template>
    </template>
    <template v-if="row" #footer><UButton @click="copyId"><template #icon><Copy :size="14" /></template>{{ t('console.requests.v15f1b62708') }}</UButton><UButton :loading="pending" @click="refresh">{{ t('console.refresh') }}</UButton><UButton v-if="failed" :disabled="!data" @click="downloadDiagnosis"><template #icon><Download :size="14" /></template>{{ t('console.requests.vdd883ecf72') }}</UButton><UButton variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton></template>
  </RecordDialog>
</template>

<style scoped>
.rq__code { margin: var(--space-3) 0 0; padding: var(--space-3); white-space: pre-wrap; word-break: break-word; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.rq__more { margin-top: var(--space-3); font-size: var(--text-sm); }
.rq__cols { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-6); align-items: start; }
@container (max-width: 720px) { .rq__cols { grid-template-columns: minmax(0, 1fr); } }
.rq__pairs { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 var(--space-6); }
.rq__pairs .rq__kv { border-bottom: 1px solid var(--line); padding: 8px 0; }
.rq__bar { display: flex; align-items: center; gap: var(--space-2); }
.rq__bar p { flex: 1; margin: 0; font-size: var(--text-xs); }
/* 尝试的关键字段平铺：三列网格，标签在上、值在下 */
.rq__grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--space-2) var(--space-4); margin: var(--space-2) 0 0; padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); }
.rq__grid dt { font-size: var(--text-xs); color: var(--text-3); }
.rq__grid dd { margin: 2px 0 0; font-size: var(--text-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.rq__more summary { cursor: pointer; color: var(--text-2); margin-bottom: var(--space-2); }
.rq__kv { display: flex; justify-content: space-between; gap: 12px; padding: 4px 0; font-size: var(--text-sm); }
.rq__kv.is-sub > :first-child { padding-left: 12px; color: var(--text-3); }.rq__kv > :last-child { text-align: right; overflow-wrap: anywhere; }
.rq__attempt { border-top: 1px solid var(--line); padding: 12px 0; display: grid; gap: 6px; }
.rd__go { display: inline-grid; place-items: center; width: 22px; height: 22px; margin-left: 2px; padding: 0; border: 0; border-radius: var(--radius-sm); background: none; color: var(--accent-text); cursor: pointer; }
.rd__go:hover { background: var(--surface-hover); }
.rd__next { display: flex; gap: var(--space-2); margin-top: var(--space-3); }
/* 尝试时间线：左侧圆点 + 竖线，最后一次（即记录本身）加粗 */
.rd__tl { margin: 0; padding: 0; list-style: none; display: grid; }
.rd__tl li { position: relative; padding: 0 0 var(--space-3) 20px; }
.rd__tl li:not(.is-last)::before { content: ''; position: absolute; left: 4px; top: 14px; bottom: 0; width: 2px; background: var(--line); }
.rd__dot { position: absolute; left: 0; top: 5px; width: 10px; height: 10px; border-radius: 50%; }
.rd__dot.is-ok { background: var(--ok-solid); }
.rd__dot.is-warn { background: var(--warn-solid); }
.rd__dot.is-danger { background: var(--danger-solid); }
.rd__tl-main { display: flex; align-items: center; gap: var(--space-2); min-height: 20px; font-size: var(--text-sm); }
.rd__tl-n { color: var(--text-2); }
.rd__tl-acc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
.is-last .rd__tl-acc { font-weight: 600; }
.rd__chip { padding: 0 6px; border-radius: var(--radius-sm); background: var(--surface-2); font-size: var(--text-xs); font-weight: 600; color: var(--text-2); }
.rd__tl-ms { margin-left: auto; }
.rd__tl-why { margin: 2px 0 0; font-size: var(--text-xs); color: var(--text-2); }
.rd__dot.is-neutral { background: var(--text-3); }
.rd__dot.is-info { background: var(--info-solid); }
</style>
