<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { computed, ref, watch, nextTick, onActivated } from 'vue'
import { ChevronsDownUp, ChevronsUpDown, Ellipsis, RefreshCw, Search, Trash2 } from '@lucide/vue'
import { useRoute, useRouter, onBeforeRouteLeave } from 'vue-router'
import type { LocationQueryRaw } from 'vue-router'
import { UButton, UColumnSettings, UDialog, UEmpty, UIconButton, UInput, UMenu, UNotice, UPagination, USelect, UTag } from '@/ui'
import GatewayErrorsTable from '@/domain/request/GatewayErrorsTable.vue'
import PageHeader from '@/layout/PageHeader.vue'
import CardRow from '@/patterns/CardRow.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import UsageKpis from '@/domain/request/UsageKpis.vue'
import HealthCard from '@/domain/request/HealthCard.vue'
import type { HourPick } from '@/domain/request/HealthCard.vue'
import HotspotPanel from '@/domain/request/HotspotPanel.vue'
import type { Dimension } from '@/domain/request/HotspotPanel.vue'
import LatencyCard from '@/domain/request/LatencyCard.vue'
import ErrorReasonsCard from '@/domain/request/ErrorReasonsCard.vue'
import RequestTable from '@/domain/request/RequestTable.vue'
import RequestDialog from '@/domain/request/RequestDialog.vue'
import { provideUsageDetails } from '@/domain/request/useUsageDetails'
import { DEFAULT_REQUEST_COLUMNS, requestColumns } from '@/domain/request/requestColumns'
import { getUsageRecordInsightsOverview, getUsageRecords, getUsageClearBoundary, clearUsageRecords } from '@/api/modules/usage'
import type { UsageListRecord, UsageErrorReason, UsagePageQuery, UsageRecordStatus, UsageSort } from '@/api/modules/usage'
import { useColumnVisibility } from '@/composables/useColumnVisibility'
import { useRemoteData } from '@/composables/useRemoteData'
import { useScope } from '@/composables/useScope'
import { useTimeRange } from '@/composables/useTimeRange'
import { formatDate, t } from '@/i18n'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'

defineOptions({ name: 'RequestsView' })
provideUsageDetails()
const active = ref(true)
const { scope } = useScope()
const { query: timeQuery, refreshTime, resourceKey: timeResourceKey } = useTimeRange()
const localTime = ref({ ...timeQuery.value }), localScope = ref(scope.value)
const localResource = ref(timeResourceKey())
watch([timeQuery, scope], () => { if (active.value) { localTime.value = { ...timeQuery.value }; localScope.value = scope.value; localResource.value = timeResourceKey() } }, { flush: 'sync' })
const resourceKey = () => localResource.value + ':' + localScope.value
const query = computed(() => ({ ...localTime.value, provider: localScope.value === 'all' ? undefined : localScope.value }))
const route = useRoute()
const collapsed = ref(localStorage.getItem('muxrelay-console-rq-collapsed') === '1')
watch(collapsed, value => localStorage.setItem('muxrelay-console-rq-collapsed', value ? '1' : '0'))
const page = ref(1), pageSize = ref(20), selectedId = ref<string | null>(null)
const pendingPosition = ref<number | null>(null), selectedPosition = ref(0), recordTotal = ref(0)
const sort = ref<UsageSort>('time'), direction = ref<'asc' | 'desc'>('desc')
const router = useRouter()
const search = ref(''), result = ref<UsageRecordStatus | 'retried' | 'gateway'>('all'), transport = ref('all')
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
const focus = ref<{ dim: Dimension, id: string, label: string } | null>(null)
const bucket = ref<(HourPick & { interval?: { startTime: string, endTime: string }, label?: string }) | null>(null)
const reason = ref<Pick<UsageErrorReason, 'code' | 'source'> | null>(null)
const windowRange = ref<{ startTime: string, endTime: string } | null>(null)
// 「网关错误」是结果筛选的一项：这类运维事件没有请求记录，由独立接口查询，不混入「全部」分页；
// 上方统计卡的点选只作用于请求记录，点选时回到「全部」
const gateway = computed(() => result.value === 'gateway')
const gatewayTotal = ref<number>()
watch([focus, bucket, reason, windowRange], values => { if (values.some(Boolean) && gateway.value) result.value = 'all' })
const confirmClear = ref(false), clearing = ref(false), clearError = ref('')
const toast = useToast()
const { data: clearBoundary, loading: boundaryLoading, error: boundaryError, refresh: reloadBoundary } = useRemoteData(signal => confirmClear.value ? getUsageClearBoundary({ signal, silent: true }) : Promise.resolve(null))
async function clearLogs() {
  if (!clearBoundary.value || clearing.value) return
  clearing.value = true; clearError.value = ''
  try {
    await clearUsageRecords(clearBoundary.value.before, { silent: true })
    confirmClear.value = false; toast.push(t('console.requests.logsCleared'), 'success'); refresh()
  } catch (cause) { clearError.value = operationError(cause) }
  finally { clearing.value = false }
}
const filters = computed<Partial<UsagePageQuery>>(() => {
  const f = focus.value
  const field = f ? ({ model: 'model', account: 'accountId', key: 'clientApiKeyId', upstream: 'provider', transport: 'transport', endpoint: 'endpoint', source: 'errorOrigin' } as const)[f.dim] : undefined
  // 下钻只改变记录区；首桶可能早于查询起点，不能把统计范围外的请求带进列表。
  const interval = windowRange.value ?? bucket.value?.interval
  // 成功段使用请求终态下钻，不以 HTTP 2xx 筛选，避免漏掉 WebSocket 成功记录。
  const status = bucket.value?.cls === 'success' ? 'success' : result.value === 'retried' || result.value === 'gateway' ? 'all' : result.value
  return { search: searchQuery.value.trim() || undefined, status: status === 'all' && (reason.value || f?.dim === 'source') ? 'error' : status,
    errorCode: reason.value?.code, errorOrigin: reason.value?.source, httpClass: bucket.value?.cls === '4xx' ? 4 : bucket.value?.cls === '5xx' ? 5 : undefined,
    retried: result.value === 'retried' ? true : undefined, transport: transport.value === 'all' ? undefined : transport.value,
    ...(f && field ? { [field]: f.id } : {}), ...(interval ? { ...interval, period: undefined, asOf: undefined } : {}) }
})
function reset() { search.value = ''; result.value = 'all'; transport.value = 'all'; focus.value = null; bucket.value = null; reason.value = null; windowRange.value = null; syncDrilldownQuery() }
function pick(dim: Dimension, id: string, label: string) {
  if (dim === 'source') clearReason()
  focus.value = focus.value?.dim === dim && focus.value.id === id ? null : { dim, id, label }
  document.getElementById('request-records')?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}
function clearWindow() { windowRange.value = null; syncDrilldownQuery() }
function clearBucket() { bucket.value = null }
function clearReason() { reason.value = null; syncDrilldownQuery() }
function pickReason(value: UsageErrorReason) {
  if (focus.value?.dim === 'source') focus.value = null
  reason.value = reason.value?.code === value.code && reason.value.source === value.source ? null : value
  syncDrilldownQuery()
  document.getElementById('request-records')?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}
const bucketLabel = computed(() => bucket.value?.label ?? bucket.value?.cls ?? '')
const selectedBucket = computed(() => {
  const selection = bucket.value, value = overview.value
  if (!selection || selection.hour == null || !value) return selection
  const hour = value.health.points.findIndex((point, index) =>
    (Date.parse(point.bucket) < Date.parse(value.rangeStart) ? value.rangeStart : point.bucket) === selection.interval?.startTime &&
    (value.health.points[index + 1]?.bucket ?? value.rangeEnd) === selection.interval?.endTime)
  return hour < 0 ? null : { hour, cls: selection.cls }
})
const querySignature = (value: LocationQueryRaw) => JSON.stringify([value.code, value.source, value.view, value.window, value.windowEnd, value.requestId])
let appliedQuery: string | undefined
let externalEntry = false
function syncDrilldownQuery() {
  const value = { ...route.query, code: reason.value?.code, source: reason.value?.source, view: undefined, requestId: undefined,
    window: windowRange.value ? String(Date.parse(windowRange.value.startTime)) : undefined,
    windowEnd: windowRange.value ? String(Date.parse(windowRange.value.endTime)) : undefined }
  appliedQuery = querySignature(value)
  void router.replace({ query: value })
}
watch(() => route.query, value => {
  const signature = querySignature(value)
  // 返回缓存页时不重建相同条件，否则会触发分页和选中详情的重置。
  if (route.name !== 'requests' || signature === appliedQuery) return
  appliedQuery = signature
  if (typeof value.requestId === 'string') search.value = value.requestId
  if (!active.value) {
    // 外部下钻使用明确携带的范围，不能因缓存恢复而打开上次查看的详情。
    externalEntry = true
    localTime.value = { ...timeQuery.value }; localScope.value = scope.value; localResource.value = timeResourceKey()
  }
  reason.value = typeof value.code === 'string' && typeof value.source === 'string' && ['proxy', 'upstream', 'connection', 'unknown'].includes(value.source)
    ? { code: value.code, source: value.source as UsageErrorReason['source'] } : null
  focus.value = null; bucket.value = null; result.value = 'all'
  if (value.view === 'error' || value.view === 'all' || value.view === 'ok') result.value = value.view === 'ok' ? 'success' : value.view
  const from = Number(value.window), to = Number(value.windowEnd)
  windowRange.value = typeof value.window === 'string' && typeof value.windowEnd === 'string' && Number.isFinite(from) && Number.isFinite(to) && Number.isFinite(new Date(from).getTime()) && Number.isFinite(new Date(to).getTime()) && to > from
    ? { startTime: new Date(from).toISOString(), endTime: new Date(to).toISOString() } : null
}, { immediate: true })
const hasFilter = computed(() => !!(search.value || result.value !== 'all' || transport.value !== 'all' || focus.value || bucket.value || reason.value || windowRange.value))
watch(localScope, () => { if (active.value) reset() }, { flush: 'sync' })
watch(localResource, () => { if (bucket.value) clearBucket() })
watch([resourceKey, filters, sort, direction, pageSize], () => { pendingPosition.value = null; page.value = 1; selectedId.value = null })
const { data: overview, loading: overviewLoading, pending: overviewPending, error: overviewError, refresh: refreshOverview } = useRemoteData(signal => getUsageRecordInsightsOverview(query.value, { signal, silent: true }), { key: resourceKey, enabled: () => active.value })
const { data: records, loading, pending: recordsPending, error, refresh: refreshRecords } = useRemoteData(signal => gateway.value ? Promise.resolve(undefined) : getUsageRecords({ ...query.value, ...filters.value, currentPage: page.value, pageSize: pageSize.value, sort: sort.value, direction: direction.value }, { signal, silent: true }), { key: () => JSON.stringify([resourceKey(), filters.value, page.value, pageSize.value, sort.value, direction.value]), enabled: () => active.value })
watch(records, value => { if (value) page.value = Math.min(page.value, Math.max(1, Math.ceil(value.total / pageSize.value))) })
const index = computed(() => records.value?.items.findIndex(row => row.id === selectedId.value) ?? -1)
const selectedRow = ref<UsageListRecord | null>(null)
const current = computed(() => selectedId.value ? records.value?.items[index.value] ?? selectedRow.value : null)
watch(current, row => { if (row) selectedRow.value = row })
watch(index, value => { if (value >= 0) selectedPosition.value = (page.value - 1) * pageSize.value + value })
const { columns, options, toggle, reset: resetColumns } = useColumnVisibility('requests', requestColumns, DEFAULT_REQUEST_COLUMNS, ['time'])
function changeSort(key: string) { if (sort.value === key) direction.value = direction.value === 'asc' ? 'desc' : 'asc'; else { sort.value = key as UsageSort; direction.value = 'desc' } }
function move(offset: number) {
  if (loading.value) return
  const target = index.value + offset
  if (records.value?.items[target]) selectedId.value = records.value.items[target]!.id
  else if (offset < 0 && page.value > 1) { pendingPosition.value = pageSize.value - 1; page.value-- }
  else if (offset > 0 && page.value * pageSize.value < (records.value?.total ?? 0)) { pendingPosition.value = 0; page.value++ }
}
watch(page, () => { if (pendingPosition.value === null) selectedId.value = null })
watch(records, value => {
  if (value) recordTotal.value = value.total
  if (value && pendingPosition.value !== null) {
    selectedId.value = value.items[Math.min(pendingPosition.value, value.items.length - 1)]?.id ?? null
    pendingPosition.value = null
  }
})
function pickBucket(selection:HourPick) {
  if(!overview.value)return
  const point = selection.hour == null ? undefined : overview.value.health.points[selection.hour]
  const next = selection.hour == null ? undefined : overview.value.health.points[selection.hour + 1]
  const interval = point ? { startTime: Date.parse(point.bucket) < Date.parse(overview.value.rangeStart) ? overview.value.rangeStart : point.bucket, endTime: next?.bucket ?? overview.value.rangeEnd } : undefined
  if (bucket.value?.cls === selection.cls && bucket.value.interval?.startTime === interval?.startTime && bucket.value.interval?.endTime === interval?.endTime) { clearBucket(); return }
  if (selection.cls === 'success') result.value = 'all'
  const category = selection.cls === 'success' ? t('console.requests.results.success') : selection.cls
  // 保存下钻的实际区间，刷新锚点后不按新的桶索引重新解释旧选择。
  bucket.value={ ...selection, interval, label: point ? point.label + (selection.cls === 'all' ? '' : ' · ' + category) : category }
  clearWindow();page.value=1
  document.getElementById('request-records')?.scrollIntoView({behavior:'smooth',block:'start'})
}
function refresh() { refreshTime(); localTime.value = { ...timeQuery.value }; refreshOverview(); refreshRecords() }
// 离开前捕获共享滚动容器；失活后 DOM 已移走，不能再用 closest 读取位置。
let scrollTop = 0, reopenId: string | null = null
onBeforeRouteLeave(() => {
  active.value = false; scrollTop = document.getElementById('request-records')?.closest('.shell__content')?.scrollTop ?? 0
  reopenId = selectedId.value; selectedId.value = null; confirmClear.value = false
})
onActivated(() => {
  if (!active.value) {
    if (externalEntry || resourceKey() !== timeResourceKey() + ':' + scope.value) { scrollTop = 0; reopenId = null }
    externalEntry = false
    active.value = true
    localTime.value = { ...timeQuery.value }; localScope.value = scope.value; localResource.value = timeResourceKey()
    refreshOverview(); refreshRecords()
  }
  void nextTick(() => { document.getElementById('request-records')?.closest('.shell__content')?.scrollTo({ top: scrollTop }); selectedId.value = reopenId; reopenId = null })
})
</script>
<template>
  <div class="page-flow rq">
    <PageHeader :description-hint="overview ? t('console.requests.generated', { time: formatDate(overview.analytics.generatedAt) }) + ' · ' + t(overview.analytics.percentilesApproximate ? 'console.requests.approximate' : 'console.requests.exact') : undefined" :title="t('console.requests.title')" :description="t('console.requests.pageHint')">
      <template #actions>
        <UButton @click="collapsed = !collapsed"><template #icon><component :is="collapsed ? ChevronsUpDown : ChevronsDownUp" :size="14" /></template>{{ t(collapsed ? 'console.requests.expand' : 'console.requests.collapse') }}</UButton>
        <UIconButton :label="t('console.refresh')" :disabled="recordsPending || overviewPending" @click="refresh"><RefreshCw :size="15" :class="{ 'is-spin': recordsPending || overviewPending }" /></UIconButton>
      </template>
    </PageHeader>
    <UNotice v-if="overviewError" tone="danger">{{ overviewError }}</UNotice>
    <UNotice v-if="overview?.analytics.state === 'stale'" tone="danger">{{ t('console.requests.refreshFailed') }}</UNotice>
    <UsageKpis :data="overview" :loading="overviewLoading" />
    <template v-if="!collapsed">
      <CardRow follow cols="repeat(2, minmax(0, 1fr))"><HealthCard :data="overview?.health" :loading="overviewLoading" :selected="selectedBucket" @pick="pickBucket" /><HotspotPanel :query="query" :resource-key="resourceKey()" :selected="focus" @pick="pick" /></CardRow>
      <CardRow cap cols="repeat(2, minmax(0, 1fr))"><LatencyCard :data="overview?.performance" :loading="overviewLoading" /><ErrorReasonsCard :groups="overview?.errorReasons" :health="overview?.health" :loading="overviewLoading" :selected="reason ? reason.source + ':' + reason.code : null" @pick="pickReason" /></CardRow>
    </template>
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <ListPanel id="request-records" class="rq__records" :fill="false" :title="t('console.requests.records')" :count="gateway ? gatewayTotal : records?.total">
      <template #toolbar><ListToolbar>
        <template #filters>
          <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.requests.v5dd37e9fdd')" :aria-label="t('console.requests.v8e355d0549')" clearable><template #icon><Search :size="14" /></template></UInput>
          <USelect v-model="result" @update:model-value="bucket?.cls === 'success' && clearBucket()" :aria-label="t('console.requests.columns.result')" :options="(['all', 'success', 'failed', 'incomplete', 'cancelled', 'retried', 'gateway'] as const).map(value => ({ value, label: value === 'failed' ? t('console.requests.outcomes.failed') : value === 'gateway' ? t('console.requests.gatewayErrors') : t('console.requests.results.' + value) }))" />
        </template>
        <template #actions>

        <UTag v-if="windowRange" :label="t('console.requests.vac3ff4261f')" :value="formatDate(windowRange.startTime) + '–' + formatDate(windowRange.endTime)" @remove="clearWindow" />
        <UTag v-if="bucket" :label="t('console.requests.v9af291a643')" :value="bucketLabel" @remove="clearBucket" />
        <UTag v-if="focus" :label="t('console.requests.dimensions.' + focus.dim)" :value="focus.label" @remove="focus = null" />
          <UTag v-if="reason" :label="t('console.requests.errorCode')" :value="reason.code" @remove="clearReason" />
          <UButton v-if="hasFilter" size="sm" variant="ghost" @click="reset">{{ t('console.requests.v55f1033fab') }}</UButton>
          <UColumnSettings v-if="!gateway" :options="options" @toggle="toggle" @reset="resetColumns" />
          <UMenu :items="[{ key: 'clear', label: t('console.requests.clearLogs'), icon: Trash2, danger: true }]" @select="confirmClear = true"><template #trigger="{ toggle: toggleMenu, open }"><UIconButton :label="t('console.account.more')" :pressed="open" @click="toggleMenu"><Ellipsis :size="16" /></UIconButton></template></UMenu>
        </template>
      </ListToolbar></template>
      <GatewayErrorsTable v-if="gateway" v-model:page="page" v-model:page-size="pageSize" :query="query" :search="searchQuery" @total="value => gatewayTotal = value" />
      <RequestTable v-else :columns="columns" :rows="records?.items ?? []" :loading="loading" :sort-key="sort" :sort-dir="direction" @row-click="row => selectedId = row.id" @sort="changeSort">
        <template #empty><UEmpty :title="t('console.requests.va17627065d')" :hint="t('console.requests.v90153fd76a')"><template #action><UButton size="sm" @click="reset">{{ t('console.audit.reset') }}</UButton></template></UEmpty></template>
      </RequestTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="(gateway ? gatewayTotal : records?.total) ?? 0" :disabled="loading" /></template>
    </ListPanel>
    <RequestDialog :row="current" :index="selectedPosition" :total="recordTotal" :navigation-loading="loading" :navigation-error="error" @retry-navigation="refreshRecords" @close="selectedId = null; pendingPosition = null" @prev="move(-1)" @next="move(1)" />
    <UDialog :open="confirmClear" :title="t('console.requests.vf1272e1e74')" :description="t('console.requests.v6e197a33ec')" size="sm" @close="confirmClear = false">
      <UNotice v-if="clearError || boundaryError" tone="danger">{{ clearError || boundaryError }} <UButton v-if="boundaryError" @click="reloadBoundary">{{ t('console.retry') }}</UButton></UNotice>
      <p class="muted">{{ t('console.requests.v0a165d1c88') }}</p>
      <template #footer><UButton @click="confirmClear = false">{{ t('console.cancel') }}</UButton><UButton variant="danger" :loading="clearing" :disabled="boundaryLoading || !clearBoundary" @click="clearLogs">{{ t('console.requests.v3c7a4fb356') }}</UButton></template>
    </UDialog>
  </div>
</template>
<style scoped>
.rq { display: grid; gap: var(--space-4); }
.rq__kpis { gap: var(--space-3); }
/* 「查看记录」定位锚点直接挂在列表面板上：独立的空锚点元素会多占一份网格间距，且负 margin 抵消不了网格行高 */
.rq__records { scroll-margin-top: var(--space-4); }
.is-spin { animation: spin 0.8s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
