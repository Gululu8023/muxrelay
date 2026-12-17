<script setup lang="ts">
import { useRouter } from 'vue-router'
import ChartSummary from '@/patterns/ChartSummary.vue'
import { getApiKeys } from '@/api/modules/keys'
import type { UsageErrorReason, UsageListRecord } from '@/api/modules/usage'
import { computed, onDeactivated, onUnmounted, ref, shallowRef, watch } from 'vue'
import { UAreaChart, UCard, UEmpty, UIconButton, UNotice, USegmented, USparkline } from '@/ui'
import type { ChartSeries } from '@/ui'
import { getDashboardModels, getDashboardRuntime } from '@/api/modules/dashboard'
import { getUsageRecordInsightsOverview, getUsageRecords } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { useScope } from '@/composables/useScope'
import { useTimeRange } from '@/composables/useTimeRange'
import PageHeader from '@/layout/PageHeader.vue'
import CardRow from '@/patterns/CardRow.vue'
import { Activity, Boxes, Database, RefreshCw, Users } from '@lucide/vue'
import StatTile from '@/domain/dashboard/StatTile.vue'
import { statDelta } from '@/domain/dashboard/statDelta'
import { METRIC_HUE } from '@/domain/shared/metricHue'
import StatusText from '@/domain/shared/StatusText.vue'
import { fmtCompact, fmtClock } from '@/utils/format'
import { usePageState } from '@/composables/usePageCache'
import RequestDialog from '@/domain/request/RequestDialog.vue'
import { provideUsageDetails } from '@/domain/request/useUsageDetails'
import RequestTable from '@/domain/request/RequestTable.vue'
import { tokenTrendSeries } from '@/domain/request/tokenTrendSeries'
import { milliseconds, percent, requestColumns, requestFailureRate } from '@/domain/request/requestColumns'
import AccountPoolCard from '@/domain/dashboard/AccountPoolCard.vue'
import AttentionBar from '@/domain/dashboard/AttentionBar.vue'
import type { AttentionItem } from '@/domain/dashboard/AttentionBar.vue'
import HealthTimeline from '@/domain/dashboard/HealthTimeline.vue'
import ErrorReasonsCard from '@/domain/request/ErrorReasonsCard.vue'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'

const { scope } = useScope()
const { query: timeQuery, refreshTime, anchor, range, customRange } = useTimeRange()
const resourceKey = () => JSON.stringify([scope.value, range.value, range.value === 'custom' ? customRange.value : null])
const query = computed(() => ({ ...timeQuery.value, provider: scope.value === 'all' ? undefined : scope.value }))
// 同屏共享范围和锚点；不把自然日卡片、滚动预算和当前资源状态混作同一统计。
const { data: dashboard, loading: poolLoading, pending: poolPending, error: poolError, refresh: refreshPool } = useRemoteData(signal => getDashboardRuntime(query.value, { signal, silent: true, retry: false }), { cache: 'dashboard.runtime', key: resourceKey })
const { data: overview, loading, pending: overviewPending, error: overviewError, refresh: refreshOverview } = useRemoteData(signal => getUsageRecordInsightsOverview({ ...query.value, includeConcurrency: false }, { signal, silent: true, retry: false }), { cache: 'dashboard.overview', key: resourceKey })
const { data: models, pending: modelsPending, error: modelsError, refresh: refreshModels } = useRemoteData(signal => getDashboardModels(query.value, { signal, silent: true, retry: false }), { cache: 'dashboard.models', key: resourceKey })
// 账号池、统计与排名各自保留完整成功快照；一个查询失败不阻塞其他独立资源。
const pending = computed(() => poolPending.value || overviewPending.value || modelsPending.value)
const error = computed(() => poolError.value || overviewError.value || modelsError.value)
const { data: limitedKeys, pending: limitedPending, refresh: refreshLimited } = useRemoteData(signal => { void anchor.value; return getApiKeys({ page: 1, pageSize: 1, availability: 'limited' }, { signal, silent: true }) }, { cache: 'dashboard.limited', key: () => 'limited-keys' })
const router = useRouter()
provideUsageDetails()
function openReason(reason: UsageErrorReason) { void router.push({ path: '/requests', query: { code: reason.code, source: reason.source, window: String(Date.parse(overview.value!.rangeStart)), windowEnd: String(Date.parse(overview.value!.rangeEnd)) } }) }
// 最近请求固定展示最新 10 条，不做结果筛选。后端未传 status 时默认只返回成功请求，所以必须显式传 all。
const { data: recent, loading: recentLoading, pending: recentPending, error: recentError, refresh: refreshRecent } = useRemoteData(signal => getUsageRecords({ ...query.value, currentPage: 1, pageSize: 10, status: 'all', sort: 'time', direction: 'desc' }, { signal, silent: true }), { cache: 'dashboard.recent', key: () => resourceKey() })
// 后台刷新会替换最新十条。弹窗固定打开时的顺序，同一请求仍可接收更新后的观测。
const browsing = shallowRef<UsageListRecord[]>([])
const index = ref(0)
const current = computed(() => {
  const row = browsing.value[index.value]
  return row ? recent.value?.items.find(item => item.id === row.id) ?? row : null
})
function openRecent(row: UsageListRecord) {
  browsing.value = recent.value?.items ?? []
  index.value = browsing.value.findIndex(item => item.id === row.id)
}
function closeRecent() { browsing.value = [] }
watch(resourceKey, closeRecent)
onDeactivated(closeRecent)
const recentCols = computed(() => requestColumns().filter(c => ['time', 'result', 'model', 'transport', 'key', 'platform', 'account', 'tokens', 'latency', 'cost'].includes(c.key)).map(c => ({ ...c, sortable: false })))
const attention = computed<AttentionItem[]>(() => {
  const pool = dashboard.value?.poolSummary
  if (!pool) return []
  const profiles = dashboard.value?.wireProfiles ?? []
  return [
    { key: 'keys', label: t('console.dashboard.keysLimited'), count: limitedKeys.value?.total ?? 0, tone: 'warn' as const, to: { path: '/keys', query: { status: 'limited' } } },
    { key: 'version-failed', label: t('console.dashboard.versionFailed'), count: profiles.filter(p => p.release?.status === 'check_failed').length, tone: 'danger' as const, to: { path: '/settings', query: { tab: 'upstream' } } },
    { key: 'version-new', label: t('console.dashboard.versionNew'), count: profiles.filter(p => p.release?.status === 'review_required').length, tone: 'warn' as const, to: { path: '/settings', query: { tab: 'upstream' } } },
    { key: 'error', label: t('console.dashboard.v75aaad1391'), count: pool.error, tone: 'danger' as const, to: { path: '/accounts', query: { status: 'error' } } },
    // 本地限额暂停是管理员设定的预期行为，不列入需要处理；额度只提示上游耗尽。
    { key: 'quota', label: t('console.dashboard.v33f581ba77'), count: pool.quotaExhausted, tone: 'warn' as const, to: { path: '/accounts', query: { status: 'quota_exhausted' } } },
    { key: 'rate', label: t('console.dashboard.ve347045e93'), count: pool.rateLimited, tone: 'info' as const, to: { path: '/accounts', query: { status: 'rate_limited' } } },
  ].filter(item => item.count > 0)
})
const tab = usePageState<'requests' | 'tokens' | 'cache' | 'latency' | 'cost'>('dashboard.tab', 'requests')
const TREND_TABS = computed(() => [
  { label: t('console.dashboard.tabs.requests'), value: 'requests' },
  { label: t('console.dashboard.tabs.tokens'), value: 'tokens' },
  { label: t('console.dashboard.tabs.cache'), value: 'cache' },
  { label: t('console.dashboard.tabs.latency'), value: 'latency' },
  { label: t('console.dashboard.tabs.cost'), value: 'cost' },
])
const empty = computed(() => !overview.value?.health.totalRequests)
const labels = computed(() => (overview.value?.health.points ?? []).map(point => point.label))
const usable = computed(() => dashboard.value?.poolSummary.normal ?? null)
const total = computed(() => dashboard.value?.poolSummary.total ?? null)
type TokenKey = 'input' | 'output' | 'cachedInput' | 'cacheWriteInput' | 'reasoningOutput' | 'total'
const tokenCount = (key: TokenKey) => {
  const cost = overview.value?.cost
  const field = { input: 'inputTokens', output: 'outputTokens', cachedInput: 'cachedInputTokens', cacheWriteInput: 'cacheWriteInputTokens', reasoningOutput: 'reasoningOutputTokens', total: 'totalTokens' } as const
  return cost?.tokenObservations[key] ? cost[field[key]] : null
}
const token = (key: TokenKey) => { const value = tokenCount(key); return value == null ? null : fmtCompact(value) }
const cacheRate = computed(() => percent(overview.value?.cost.cachedTokenRate))
const updatedAt = computed(() => dashboard.value ? fmtClock(Date.parse(dashboard.value.asOf)) : '—')
const series = computed<ChartSeries[]>(() => {
  const value = overview.value
  if (!value) return []
  if (tab.value === 'requests') return [
    { name: t('console.requests.total'), color: 'var(--accent)', values: value.health.points.map(point => point.totalRequests) },
    ...(['clientError', 'serverError'] as const).map((field, i) => ({ name: i ? '5xx' : '4xx', color: i ? 'var(--danger-solid)' : 'var(--warn-solid)', values: value.health.points.map(point => point.featureCounts.observed === point.totalRequests ? point.featureCounts[field] ?? 0 : null), type: 'bar' as const, stack: 'err', axis: 'right' as const })),
  ]
  if (tab.value === 'tokens') {
    const counts = new Map(value.health.points.map(point => [point.bucket, point.totalRequests]))
    return tokenTrendSeries(value.cost.points.map(point => ({ ...point, requests: counts.get(point.bucket) ?? 0 })))
  }
  if (tab.value === 'cache') return [{ name: t('console.requests.columns.cacheHitRate'), color: 'var(--c-purple-solid)', values: value.cost.points.map(point => point.cachedTokenRate == null ? null : point.cachedTokenRate * 100) }]
  if (tab.value === 'latency') return [
    { name: t('console.dashboard.vb026d3dc75'), color: 'var(--c-purple-solid)', values: value.performance.points.map(point => point.latencyP50Ms) },
    { name: t('console.requests.firstTextP50'), color: 'var(--ok-solid)', values: value.performance.points.map(point => point.firstTextP50Ms), axis: 'right', fill: false },
  ]
  // 金额原文用于所有数值展示；Number 仅作为图表坐标，不参与金额累计或计价。
  return (['estimatedCost', 'noCacheCost'] as const).map((field, i) => ({ name: t('console.requests.costMetrics.' + field), color: i ? 'var(--text-3)' : 'var(--accent)', values: value.cost.points.map(point => point[field] === null ? null : Number(point[field])), dashed: !!i }))
})
const summary = computed(() => {
  const value = overview.value
  const row = (label: string, val: string | null, color: string | null = null, hint?: string) => ({ label, value: val ?? '—', color, hint })
  if (tab.value === 'requests') return [row(t('console.requests.total'), value ? fmtCompact(value.health.totalRequests) : null, 'var(--accent)'), ...(['clientError','serverError'] as const).map((key,i) => row(i ? t('console.dashboard.vb4c279dc8d') : t('console.dashboard.v7e7796c637'), value?.health.featureCounts.observed === value?.health.totalRequests && value ? fmtCompact(value.health.featureCounts[key] ?? 0) : null, i ? 'var(--danger-solid)' : 'var(--warn-solid)')), row(t('console.requests.failureRate'), percent(requestFailureRate(value?.health)), null, t('console.requests.failureRateHint'))]
  if (tab.value === 'tokens') return [row(t('console.requests.tokens.inputTokens'), token('input'), 'var(--info-solid)'), row(t('console.pricing.prices.cacheRead'), token('cachedInput'), 'var(--c-purple-solid)'), row(t('console.pricing.prices.cacheWrite'), token('cacheWriteInput'), 'var(--text-3)'), row(t('console.requests.tokens.outputTokens'), token('output'), 'var(--ok-solid)'), row(t('console.requests.tokens.reasoningOutputTokens'), token('reasoningOutput'), 'var(--warn-solid)')]
  if (tab.value === 'cache') return [row(t('console.requests.columns.cacheHitRate'), cacheRate.value, 'var(--c-purple-solid)', t('console.requests.cacheHint')), row(t('console.pricing.prices.cacheRead'), token('cachedInput')), row(t('console.pricing.prices.cacheWrite'), token('cacheWriteInput')), row(t('console.requests.tokens.inputTokens'), token('input'))]
  if (tab.value === 'latency') return [row(t('console.dashboard.vb026d3dc75'), milliseconds(value?.performance.latencyP50Ms), 'var(--c-purple-solid)'), row(t('console.requests.firstTextP50'), milliseconds(value?.performance.firstTextP50Ms), 'var(--ok-solid)', value ? t('console.requests.firstTextSamples', { count: value.performance.firstTextCount }) : undefined), row('RPM', dashboard.value?.currentRates?.requestsPerMinute == null ? null : formatNumber(dashboard.value.currentRates.requestsPerMinute)), row('TPM', dashboard.value?.currentRates?.tokensPerMinute == null ? null : fmtCompact(dashboard.value.currentRates.tokensPerMinute))]
  return [row(t('console.dashboard.vdd4e402aba'), value ? formatUsd(value.cost.estimatedCost) : null, 'var(--accent)'), row(t('console.dashboard.vd00baf81d5'), value ? formatUsd(value.cost.noCacheCost) : null, 'var(--text-3)'), row(t('console.dashboard.v47969b7453'), value ? formatUsd(value.cost.cacheSavings) : null), row(t('console.dashboard.ve210470f57'), value ? formatUsd(value.cost.costPerRequest) : null)]
})
function point(si: number, pi: number) {
  if (tab.value === 'cost') return formatUsd(overview.value?.cost.points[pi]?.[si ? 'noCacheCost' : 'estimatedCost'] ?? null)
  const value = series.value[si]?.values[pi]
  return value == null ? '—' : tab.value === 'latency' ? milliseconds(value) : tab.value === 'cache' ? percent(value / 100)! : fmtCompact(value)
}
let refreshTimer: ReturnType<typeof setTimeout> | undefined
function refresh() { refreshTime(); refreshPool(); refreshOverview(); refreshModels(); refreshRecent(); refreshLimited() }
function scheduleRefresh() {
  clearTimeout(refreshTimer)
  if (!document.hidden && !pending.value && !recentPending.value && !limitedPending.value && !['custom', 'yesterday'].includes(range.value)) refreshTimer = setTimeout(refresh, 30_000)
}
// 等本轮查询结束再计时，慢请求不会被固定间隔反复取消。
watch([pending, recentPending, limitedPending, range], scheduleRefresh, { immediate: true })
function visible() { clearTimeout(refreshTimer); if (!document.hidden && !pending.value && !recentPending.value && !limitedPending.value) refresh() }
document.addEventListener('visibilitychange', visible)
onUnmounted(() => { clearTimeout(refreshTimer); document.removeEventListener('visibilitychange', visible) })
function move(offset: number) { if (browsing.value[index.value + offset]) index.value += offset }
</script>
<template>
  <div class="page-flow dash">
    <PageHeader :description-hint="t('console.dashboard.updated', { at: updatedAt }) + (overview ? ' · ' + t('console.requests.generated', { time: formatDate(overview.analytics.generatedAt) }) + ' · ' + t(overview.analytics.percentilesApproximate ? 'console.requests.approximate' : 'console.requests.exact') : '')" :title="t('console.dashboard.title')" :description="t('console.dashboard.pageHint')"><template #actions><UIconButton :label="t('console.refresh')" :disabled="pending || recentPending || limitedPending" @click="refresh"><RefreshCw :size="15" :class="{ 'is-spin': pending || recentPending || limitedPending }" /></UIconButton></template></PageHeader>
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UNotice v-if="overview?.analytics.state === 'stale'" tone="danger">{{ t('console.requests.refreshFailed') }}</UNotice>

    <AttentionBar :items="attention" :loading="poolLoading" />

    <CardRow cols="repeat(4, minmax(0, 1fr))" class="dash__kpis">
      <StatTile :label="t('console.dashboard.availableAccounts')" :icon="Users" :hue="METRIC_HUE.accounts" :value="usable" :loading="poolLoading"  :foot="[{ label: t('common.v76e547a8fa'), value: total == null ? null : fmtCompact(total) }, { label: t('console.dashboard.healthStates.unavailable'), value: total == null || usable == null ? null : fmtCompact(total - usable), tone: (total ?? 0) - (usable ?? 0) ? 'danger' : undefined }]" />
      <StatTile :label="t('console.requests.diagnosticColumns.requestCount')" :icon="Activity" :hue="METRIC_HUE.requests" :delta="statDelta(overview?.comparison?.requestsPercent, '%', 'up')" :value="overview?.health.totalRequests" compact :loading="loading"  :foot="[{ label: 'RPM', value: dashboard?.currentRates?.requestsPerMinute == null ? null : formatNumber(dashboard.currentRates.requestsPerMinute), tone: 'info' }, { label: 'TPM', value: dashboard?.currentRates?.tokensPerMinute ?? null, tone: 'info' }]">
        <USparkline :points="overview?.health.points.map(point => point.totalRequests) ?? []" color="var(--c-blue-solid)" />
      </StatTile>
      <StatTile :label="t('console.dashboard.v11ecd117e4')" :icon="Boxes" :hue="METRIC_HUE.tokens" :delta="statDelta(overview?.comparison?.tokensPercent, '%', 'up')" :value="tokenCount('total')" compact :loading="loading"  :note="overview ? t('console.requests.coverage', { ...overview.cost.coverage }) : undefined" :foot="[{ label: t('common.vef899af5d2'), value: [tokenCount('input'), tokenCount('output')] }, { label: t('console.dashboard.vdd4e402aba'), value: overview ? formatUsd(overview.cost.estimatedCost) : null, tone: overview && (overview.cost.coverage.partial + overview.cost.coverage.unknown) ? 'warn' : undefined }]">
        <USparkline v-if="overview?.cost.points.every(point => point.tokenObservations.input > 0)" :points="overview.cost.points.map(point => point.inputTokens)" color="var(--c-cyan-solid)" />
      </StatTile>
      <StatTile :label="t('console.requests.columns.cacheHitRate')" :icon="Database" :hue="METRIC_HUE.cache" :delta="statDelta(overview?.comparison?.cachePoints, 'pt', 'up')" :value="cacheRate" :loading="loading"  :foot="[{ label: t('console.dashboard.v0be6347efb'), value: tokenCount('cachedInput') }, { label: t('console.portal.tokens.inputTokens'), value: tokenCount('input') }]">
        <USparkline v-if="overview?.cost.points.every(point => point.cachedTokenRate != null)" :points="overview.cost.points.map(point => point.cachedTokenRate! * 100)" color="var(--c-purple-solid)" />
      </StatTile>
    </CardRow>

    <CardRow cap cols="minmax(0, 2fr) minmax(0, 1fr)">
      <UCard :title="t('console.dashboard.trend')" :description="overview ? t('console.dashboard.trendGranularity.' + overview.granularity) : undefined" class="dash__trend">
        <template #actions>
          <USegmented v-model="tab" size="sm" :aria-label="t('console.dashboard.v7b4a01b186')" :options="TREND_TABS" />
        </template>
        <ChartSummary :items="summary.map(it => ({ key: it.label, ...it, value: empty ? null : it.value }))" />
        <div v-if="loading" class="dash__chart-skel" />
        <UEmpty v-else-if="empty" :title="t('console.dashboard.v15abb90445')" :hint="t('console.dashboard.v6b894a2551')" />
        <UAreaChart v-else :series="series" :labels="labels" :format-axis="tab === 'cache' ? (value: number) => percent(value / 100)! : tab === 'latency' ? milliseconds : undefined" :format-point="point" :height="220" fill partial-last />
      </UCard>
      <ErrorReasonsCard :groups="overview?.errorReasons" :health="overview?.health" :loading="loading" :title="t('console.requests.errorReasons')" :description="t('console.dashboard.errorRange')" @pick="openReason" />
    </CardRow>

    <AccountPoolCard :accounts="dashboard?.poolAccounts ?? []" :pool="dashboard?.poolSummary" :capacity="dashboard?.capacityInfo" :strategy="dashboard?.rotationStrategy" :models="models?.items ?? []" :loading="poolLoading" />

    <HealthTimeline :data="dashboard?.healthTimeline" :as-of="dashboard?.asOf" :loading="poolLoading" />

    <UNotice v-if="recentError" tone="danger">{{ recentError }}</UNotice>
    <UCard :title="t('console.dashboard.recent')" :description="t('console.dashboard.vd978a19b61')" flush>
      <template #actions>
        <StatusText :tone="error || recentError ? 'danger' : 'ok'">{{ t(error || recentError ? 'console.dashboard.refreshFailed' : 'console.dashboard.live') }}</StatusText>
      </template>
      <RequestTable :columns="recentCols" :rows="recent?.items ?? []" :loading="recentLoading" @row-click="openRecent">
        <template #empty>
          <UEmpty :title="t('common.v8789aaa26c')" :hint="t('console.dashboard.v5721d2db7d')" />
        </template>
      </RequestTable>
    </UCard>
    <RequestDialog :row="current" :index="index" :total="browsing.length" @close="closeRecent" @prev="move(-1)" @next="move(1)" />
  </div>
</template>

<style scoped>
.dash__kpis { gap: var(--space-3); }
.dash__kpis :deep(.st) { min-height: 100%; }
/* 单行：标签在左、数值在右，统计条高度约 36px，不把趋势卡撑高 */
.dash__trend :deep(.u-card__body) { display: flex; flex-direction: column; }
.dash__chart-skel { height: 250px; border-radius: var(--radius-md); background: var(--surface-2); }
</style>
