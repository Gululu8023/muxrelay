<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { Pencil, Plus, RefreshCw, Search, Trash2 } from '@lucide/vue'
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { ACTION_TONE, UBadge, UButton, UIconButton, UDialog, UEmpty, UField, UInput, UNotice, UPagination, USelect, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import BatchSummary from '@/patterns/BatchSummary.vue'
import BatchResults from '@/patterns/BatchResults.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import type { BatchState } from '@/patterns/batch'
import EnumChip from '@/domain/shared/EnumChip.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import PriceEditor from '@/domain/pricing/PriceEditor.vue'
import PriceSyncDialog from '@/domain/pricing/PriceSyncDialog.vue'
import { formatMultiplier, multiplierBps } from '@/domain/pricing/amounts'
import { getPricing, updatePricing } from '@/api/modules/pricing'
import type { PriceRow, PricingChange } from '@/api/modules/pricing'
import { ApiError } from '@/api/request'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useScope } from '@/composables/useScope'
import { operationError } from '@/utils/errors'
import { formatDate, formatUsd, t } from '@/i18n'
const { scope } = useScope(), search = usePageState('pricing.search', ''), source = usePageState('pricing.source', ''), page = usePageState('pricing.page', 1), pageSize = usePageState('pricing.size', 20)
usePageScope('pricing', () => scope.value, page)
const provider = computed(() => scope.value === 'all' ? undefined : scope.value)
type SelectedPrice = PriceRow & { configRevision: number }
const selected = ref<Record<string, SelectedPrice>>({}), editorOpen = ref(false), editing = ref<PriceRow | null>(null), syncOpen = ref(false)
const action = ref<'multiplier' | 'reset' | 'delete' | null>(null), multiplier = ref('1'), targets = ref<PriceRow[]>([]), actionRevision = ref(0), busy = ref(false), stop = ref(false), blocked = ref(false), checked = ref(false), error = ref('')
type ItemResult = { id: string, model: string, provider: string, status: BatchState, message: string, active?: boolean }
const results = ref<ItemResult[]>([]), preparing = ref(false), prepareError = ref('')
let controller = new AbortController()
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, source, scope, pageSize], () => { page.value = 1; selected.value = {}; if (action.value && !results.value.length) closeAction() })
const filters = () => ({ search: searchQuery.value.trim() || undefined, source: source.value || undefined, provider: provider.value })
let checkRequested = false
const { data, loading, error: loadError, refresh } = useRemoteData(signal => {
  const checking = checkRequested; checkRequested = false
  return getPricing({ page: page.value, pageSize: pageSize.value, ...filters() }, { signal, silent: true }).then(value => {
    // 操作结束或手动重读触发的查询成功后，才允许操作者确认已核对。
    if (checking && !signal.aborted && blocked.value) checked.value = true
    return value
  })
}, { cache: 'pricing', key: () => JSON.stringify([scope.value, searchQuery.value, source.value, page.value, pageSize.value]) })
const count = computed(() => Object.keys(selected.value).length), selectedIds = computed(() => new Set(Object.keys(selected.value))), allSelected = computed(() => !!data.value?.items.length && data.value.items.every(row => !!selected.value[row.id])), someSelected = computed(() => data.value?.items.some(row => !!selected.value[row.id]) && !allSelected.value)
// 单价列表头带单位（每百万 Token，单元格已有 $），标准档与未乘倍率的口径放在表头悬停说明里。
const PRICE_COLUMNS = ['input', 'output', 'cacheRead', 'cacheWrite']
const columns = computed<TableColumn[]>(() => ['provider', 'model', 'source', 'input', 'output', 'cacheRead', 'cacheWrite', 'multiplier', 'actions'].map(key => ({ key, label: key === 'actions' ? '' : t('console.pricing.columns.' + key) + (PRICE_COLUMNS.includes(key) ? ' /1M' : ''), hint: PRICE_COLUMNS.includes(key) ? t('console.pricing.priceHint') : key === 'multiplier' ? t('console.pricing.multiplierColumnHint') : undefined, width: ({ provider: '128px', model: '280px', source: '104px', input: '108px', output: '108px', cacheRead: '120px', cacheWrite: '144px', multiplier: '80px', actions: '88px' } as Record<string, string>)[key], kind: key === 'actions' ? 'actions' : ['input', 'output', 'cacheRead', 'cacheWrite', 'multiplier'].includes(key) ? 'number' : undefined })))
function toggle(id: string) { if (selected.value[id]) delete selected.value[id]; else { const row = data.value?.items.find(row => row.id === id); if (row && data.value) selected.value[id] = { ...row, configRevision: data.value.configRevision } } }
function toggleAll() { if (!data.value) return; if (allSelected.value) for (const row of data.value.items) delete selected.value[row.id]; else for (const row of data.value.items) selected.value[row.id] = { ...row, configRevision: data.value.configRevision } }
function edit(row: PriceRow | null) { if (busy.value) return; editing.value = row; editorOpen.value = true }
function openAction(value: 'multiplier' | 'reset' | 'delete', row?: PriceRow) {
  if (!data.value || action.value || busy.value || blocked.value || (!row && !count.value)) return
  controller = new AbortController()
  action.value = value; results.value = []; error.value = ''; prepareError.value = ''; stop.value = false; multiplier.value = '1'
  if (row) { targets.value = [row]; actionRevision.value = data.value.configRevision }
  else void prepareSelection()
}
const reviewError = computed(() => prepareError.value || (action.value !== 'delete' && targets.value.length && data.value && data.value.configRevision > actionRevision.value ? t('console.pricing.selectionChanged') : ''))
async function prepareSelection() {
  if (preparing.value || busy.value) return
  const signal = controller.signal, rows = Object.values(selected.value), query = filters()
  preparing.value = true; prepareError.value = ''; targets.value = []
  try {
    // 目录共用一个配置版本。跨页旧快照必须按同一版本补齐，不能把当前页的新版本套在旧倍率上。
    const current = new Map<string, PriceRow>()
    for (let page = 1; current.size < rows.length; page++) {
      const result = await getPricing({ ...query, page, pageSize: 100 }, { signal, silent: true })
      if (signal.aborted) return
      if (page === 1) {
        actionRevision.value = result.configRevision
        for (const row of rows) if (row.configRevision === result.configRevision) current.set(row.id, row)
      } else if (result.configRevision !== actionRevision.value) { prepareError.value = t('console.pricing.selectionChanged'); return }
      for (const row of result.items) if (selected.value[row.id]) current.set(row.id, row)
      if (result.page * result.pageSize >= result.total) break
    }
    if (current.size !== rows.length) { prepareError.value = t('console.pricing.selectionMissing'); refresh(); return }
    targets.value = rows.map(row => current.get(row.id)!)
  } catch (cause) { if (!signal.aborted) prepareError.value = operationError(cause) }
  finally { if (!signal.aborted) preparing.value = false }
}
async function execute() {
  if (busy.value || blocked.value || preparing.value || reviewError.value || !targets.value.length || !action.value || results.value.length || (action.value === 'multiplier' && multiplierBps(multiplier.value) === null)) return
  busy.value = true; stop.value = false
  results.value = targets.value.map(row => ({ id: row.id, model: row.model, provider: row.provider, status: 'pending', message: '' }))
  const change: PricingChange = action.value === 'multiplier' ? { action: 'multiplier', multiplierBps: multiplierBps(multiplier.value)! } : { action: action.value }
  const batches: ItemResult[][] = []
  for (const provider of new Set(results.value.map(item => item.provider))) {
    const items = results.value.filter(item => item.provider === provider)
    for (let offset = 0; offset < items.length; offset += 500) batches.push(items.slice(offset, offset + 500))
  }
  try {
    // 每批同平台最多 500 项，共用一个事务；沿已确认版本推进，未知结果不自动重放。
    for (const batch of batches) {
      if (stop.value || controller.signal.aborted) { for (const item of batch) item.status = 'skipped'; continue }
      // 同一事务内的整批项一起显示为处理中。
      for (const item of batch) item.active = true
      try {
        const result = await updatePricing({ configRevision: actionRevision.value, provider: batch[0]!.provider, models: batch.map(item => item.model), change }, { signal: controller.signal, silent: true })
        if (controller.signal.aborted) return
        actionRevision.value = result.configRevision
        for (const item of batch) { item.status = 'success'; delete selected.value[item.id] }
      } catch (cause) {
        if (controller.signal.aborted) return
        const knownFailure = cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408
        const status = !knownFailure ? 'unknown' : cause.status === 409 ? 'conflict' : 'failed'
        for (const item of batch) { item.status = status; item.message = operationError(cause) }
        if (status !== 'failed') { stop.value = true; blocked.value = true; checked.value = false }
      } finally { for (const item of batch) item.active = false }
    }
  // 批量结束后的刷新发生在操作之后，读到的就是最新数据，可作为核对依据；确认仍须操作者点击「已核对」
  } finally { if (!controller.signal.aborted) { busy.value = false; if (blocked.value) checkRequested = true; refresh() } }
}
// 批量弹窗：所选模型按平台计数，明细折叠；倍率输入实时校验，说明随字段显示。
const summaryItems = computed(() => targets.value.map(row => ({ id: row.id, label: row.model, provider: row.provider })))
const providerGroups = computed(() => [...new Set(targets.value.map(row => row.provider))].map(key => ({ key, label: key, count: targets.value.filter(row => row.provider === key).length })))
// 设置倍率时附带当前倍率分布，便于判断这次会覆盖哪些人工倍率。
const summaryGroups = computed(() => action.value !== 'multiplier' ? providerGroups.value : [...providerGroups.value, ...[...new Set(targets.value.map(row => row.multiplierBps))].sort((a, b) => a - b).map(bps => ({ key: 'multiplier:' + bps, label: t('console.pricing.currentMultiplier', { value: formatMultiplier(bps) }), count: targets.value.filter(row => row.multiplierBps === bps).length }))])
const resultItems = computed(() => results.value.map(item => ({ id: item.id, label: item.provider + ' · ' + item.model, state: item.status, message: item.message, active: item.active })))
const multiplierInvalid = computed(() => action.value === 'multiplier' && multiplierBps(multiplier.value) === null)
const actionButton = computed(() => t(action.value === 'multiplier' ? 'console.pricing.setMultiplier' : action.value === 'delete' ? 'console.delete' : 'console.pricing.reset'))
function checkLatest() { if (busy.value) return; checkRequested = true; checked.value = false; refresh() }
function acknowledge() { if (!checked.value) return; blocked.value = false; checked.value = false; action.value = null; results.value = []; error.value = '' }
function closeAction() { if (!busy.value) { controller.abort(); preparing.value = false; action.value = null } }
onBeforeRouteLeave(() => !busy.value)
onScopeDispose(() => controller.abort())
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.pricing.title')" :description="t('console.pricing.pageHint')" />
    <UNotice v-if="loadError || error" tone="danger">{{ loadError || error }}</UNotice>
    <UNotice v-if="blocked" tone="warn">{{ t(checked ? 'console.pricing.bulkRecheck' : 'console.pricing.bulkReadBeforeCheck') }}<template #actions><UButton v-if="!checked" size="sm" :loading="loading" @click="checkLatest">{{ t('console.reconcile.retry') }}</UButton><UButton v-else size="sm" @click="acknowledge">{{ t('console.reconcile.checked') }}</UButton></template></UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar><template #filters><UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.pricing.search')" :aria-label="t('console.pricing.search')" clearable><template #icon><Search :size="14" /></template></UInput><USelect v-model="source" :options="['', 'builtin', 'synced', 'manual'].map(value => ({ value, label: t('console.pricing.sources.' + (value || 'all')) }))" :aria-label="t('console.pricing.source')" /></template><template #actions><span class="faint pr__sync">{{ t('console.pricing.lastSync') }} {{ formatDate(data?.syncedAt ?? null) }}</span><UButton :disabled="!data || busy || blocked" @click="syncOpen = true"><template #icon><RefreshCw :size="14" /></template>{{ t('console.pricing.sync') }}</UButton><UButton variant="primary" :disabled="!data || busy || blocked" @click="edit(null)"><template #icon><Plus :size="15" /></template>{{ t('console.pricing.add') }}</UButton></template></ListToolbar></template>
      <template v-if="count" #bulk><BulkBar :count="count" @clear="selected = {}"><UButton size="sm" :disabled="busy || blocked || !data" @click="openAction('multiplier')">{{ t('console.pricing.setMultiplier') }}</UButton><UButton size="sm" :disabled="busy || blocked || !data" @click="openAction('reset')">{{ t('console.pricing.reset') }}</UButton></BulkBar></template>
      <UTable :columns="columns" :rows="data?.items ?? []" :loading="loading" selectable :selected="selectedIds" :all-selected="allSelected" :some-selected="!!someSelected" @toggle="toggle" @toggle-all="toggleAll" :interactive="false">
        <template #cell-provider="{ row }"><ProviderMark v-if="row.provider === 'openai' || row.provider === 'anthropic'" :provider="row.provider" /><span v-else>{{ row.provider }}</span></template>
        <template #cell-model="{ row }"><div class="pr__m"><span class="mono" :title="row.model">{{ row.model }}</span><EnumChip v-if="row.image" :label="t('console.pricing.bands.image')" /></div></template>
        <template #cell-source="{ row }"><UBadge v-if="row.source === 'manual'" tone="accent">{{ t('console.pricing.sources.' + row.source) }}</UBadge><EnumChip v-else :label="t('console.pricing.sources.' + row.source)" /></template>
        <template #cell-input="{ row }">{{ formatUsd(row.standard?.input ?? null, 'exact') }}</template>
        <template #cell-output="{ row }">{{ formatUsd(row.standard?.output ?? null, 'exact') }}</template>
        <template #cell-cacheRead="{ row }">{{ formatUsd(row.standard?.cacheRead ?? null, 'exact') }}</template>
        <template #cell-cacheWrite="{ row }"><span v-if="row.cacheWritePrices?.unified != null" class="pr__write"><small v-if="row.provider === 'anthropic'" class="faint">{{ t('console.pricing.cacheUnified') }}</small>{{ formatUsd(row.cacheWritePrices.unified, 'exact') }}</span><span v-else-if="row.cacheWritePrices" class="pr__write"><span><small class="faint">{{ t('console.pricing.cache5m') }}</small> {{ formatUsd(row.cacheWritePrices.fiveMinutes, 'exact') }}</span><span><small class="faint">{{ t('console.pricing.cache1h') }}</small> {{ formatUsd(row.cacheWritePrices.oneHour, 'exact') }}</span></span><span v-else>{{ t('common.values.unknown') }}</span></template>
        
        <template #cell-multiplier="{ row }">×{{ formatMultiplier(row.multiplierBps) }}</template>
        <template #cell-actions="{ row }"><div class="row-actions"><UIconButton :label="t('console.edit')" size="sm" :tone="ACTION_TONE.edit" :disabled="busy" @click.stop="edit(row)"><Pencil :size="15" /></UIconButton><UIconButton v-if="row.deletable" :label="t('console.delete')" size="sm" :tone="ACTION_TONE.delete" :disabled="busy || blocked" @click.stop="openAction('delete', row)"><Trash2 :size="15" /></UIconButton><span v-else class="pr__ph" aria-hidden="true" /></div></template>
        <template #empty><UEmpty :title="t('console.pricing.empty')" /></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="loading" /></template>
    </ListPanel>
    <PriceEditor :open="editorOpen" :row="editing" :providers="data?.providers ?? []" :revision="data?.configRevision ?? 0" :initial-provider="provider" @close="editorOpen = false" @saved="refresh" />
    <PriceSyncDialog :open="syncOpen" :provider="provider" @close="syncOpen = false" @saved="refresh" />
    <UDialog :open="!!action" :title="t('console.pricing.actions.' + (action ?? 'reset'))" size="sm" @close="closeAction">
      <!-- 顺序固定：风险警告 → 所选模型摘要 → 参数；执行后同一弹窗改为结果视图 -->
      <div class="pr__batch">
        <ReconcilePanel v-if="!results.length && (preparing || reviewError)" :loading="preparing" :error="reviewError" @retry="prepareSelection" />
        <template v-else-if="!results.length">
          <UNotice v-if="action === 'delete' || action === 'reset'" tone="warn">{{ t(action === 'delete' ? 'console.pricing.deleteHint' : 'console.pricing.resetHint') }}</UNotice>
          <BatchSummary :title="t('console.pricing.selectedCount', { count: targets.length })" :groups="summaryGroups" :items="summaryItems">
            <template #group="{ group }"><template v-if="group.key.startsWith('multiplier:')">{{ group.label }}</template><ProviderMark v-else :provider="group.key" :size="16" /></template>
            <template #item="{ item }"><ProviderMark :provider="item.provider" :label="false" :size="14" bare /><span class="mono">{{ item.label }}</span></template>
          </BatchSummary>
          <UField v-if="action === 'multiplier'" :label="t('console.pricing.multiplier')" :error="multiplier.trim() && multiplierInvalid ? t('console.pricing.multiplierInvalid') : undefined">
            <UInput v-model="multiplier" :aria-label="t('console.pricing.multiplier')" mono><template #icon><span class="pr__times">×</span></template></UInput>
            <small class="pr__note">{{ t('console.pricing.multiplierHint') }}</small>
          </UField>
        </template>
        <BatchResults v-else :items="resultItems" />
      </div>
      <template #footer><UButton v-if="busy" @click="stop = true">{{ t('console.pricing.stopAfterCurrent') }}</UButton><UButton v-else @click="closeAction">{{ t(results.length ? 'console.close' : 'console.cancel') }}</UButton><UButton v-if="!results.length" :variant="action === 'delete' ? 'danger' : 'primary'" :disabled="multiplierInvalid || preparing || !!reviewError || !targets.length" @click="execute">{{ actionButton }}</UButton></template>
    </UDialog>
  </div>
</template>
<style scoped>
/* 弹窗正文固定最大高度、内部滚动 */
.pr__body { max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
.pr__batch { display: grid; gap: var(--space-4); }
.pr__note { color: var(--text-2); font-size: var(--text-xs); }
.pr__times { color: var(--text-3); font-size: var(--text-sm); }
.pr__ph { display: inline-block; width: 28px; height: 28px; }
.pr__sync { font-size: var(--text-xs); }
.pr__m { display: flex; align-items: center; gap: 8px; }
.pr__m > .mono { overflow: hidden; text-overflow: ellipsis; }
.pr__write { display: inline-grid; gap: 2px; line-height: 1.3; }
.pr__old { margin-right: 6px; color: var(--text-3); text-decoration: line-through; font-size: var(--text-xs); }
.pr__n { margin-top: var(--space-3); }
.pr__diff { margin: 0; padding: 0; list-style: none; }
.pr__diff li { display: grid; grid-template-columns: auto 1fr auto auto auto; align-items: center; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.pr__diff li.is-keep { opacity: 0.7; }
</style>
