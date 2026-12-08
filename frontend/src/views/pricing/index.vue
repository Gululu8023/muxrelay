<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { Pencil, Plus, RefreshCw, Search, Trash2 } from '@lucide/vue'
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { ACTION_TONE, UBadge, UButton, UIconButton, UDialog, UEmpty, UInput, UNotice, UPagination, USelect, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import EnumChip from '@/domain/shared/EnumChip.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import PriceEditor from '@/domain/pricing/PriceEditor.vue'
import PriceSyncDialog from '@/domain/pricing/PriceSyncDialog.vue'
import { multiplierBps } from '@/domain/pricing/amounts'
import { getPricing, updatePricing } from '@/api/modules/pricing'
import type { PriceRow, PricingChange } from '@/api/modules/pricing'
import { ApiError } from '@/api/request'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useScope } from '@/composables/useScope'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'
const { scope } = useScope(), search = usePageState('pricing.search', ''), source = usePageState('pricing.source', ''), page = usePageState('pricing.page', 1), pageSize = usePageState('pricing.size', 20)
usePageScope('pricing', () => scope.value, page)
const provider = computed(() => scope.value === 'all' ? undefined : scope.value)
const selected = ref<Record<string, PriceRow>>({}), editorOpen = ref(false), editing = ref<PriceRow | null>(null), syncOpen = ref(false)
const action = ref<'multiplier' | 'reset' | 'delete' | null>(null), multiplier = ref('1'), targets = ref<PriceRow[]>([]), actionRevision = ref(0), busy = ref(false), stop = ref(false), blocked = ref(false), checked = ref(false), error = ref('')
type ItemResult = { id: string, model: string, provider: string, status: 'pending' | 'success' | 'failed' | 'unknown' | 'skipped', message: string }
const results = ref<ItemResult[]>([]), controller = new AbortController()
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, source, scope, pageSize], () => { page.value = 1; selected.value = {} })
let checkRequested = false
const { data, loading, error: loadError, refresh } = useRemoteData(signal => {
  const checking = checkRequested; checkRequested = false
  return getPricing({ page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined, source: source.value || undefined, provider: provider.value }, { signal, silent: true }).then(value => {
    // 自动刷新不能代表用户已经核对未知结果；仅显式核对后的成功响应允许确认。
    if (checking && !signal.aborted && blocked.value) checked.value = true
    return value
  })
}, { cache: 'pricing', key: () => JSON.stringify([scope.value, searchQuery.value, source.value, page.value, pageSize.value]) })
const count = computed(() => Object.keys(selected.value).length), selectedIds = computed(() => new Set(Object.keys(selected.value))), allSelected = computed(() => !!data.value?.items.length && data.value.items.every(row => !!selected.value[row.id])), someSelected = computed(() => data.value?.items.some(row => !!selected.value[row.id]) && !allSelected.value)
const columns = computed<TableColumn[]>(() => ['provider', 'model', 'source', 'input', 'output', 'cacheRead', 'cacheWrite', 'multiplier', 'actions'].map(key => ({ key, label: key === 'actions' ? '' : t('console.pricing.columns.' + key), width: ({ provider: '128px', model: '280px', source: '104px', input: '108px', output: '108px', cacheRead: '120px', cacheWrite: '144px', multiplier: '80px', actions: '88px' } as Record<string, string>)[key], kind: key === 'actions' ? 'actions' : ['input', 'output', 'cacheRead', 'cacheWrite', 'multiplier'].includes(key) ? 'number' : undefined })))
function toggle(id: string) { if (selected.value[id]) delete selected.value[id]; else { const row = data.value?.items.find(row => row.id === id); if (row) selected.value[id] = row } }
function toggleAll() { if (!data.value) return; if (allSelected.value) for (const row of data.value.items) delete selected.value[row.id]; else for (const row of data.value.items) selected.value[row.id] = row }
function edit(row: PriceRow | null) { if (busy.value) return; editing.value = row; editorOpen.value = true }
function openAction(value: 'multiplier' | 'reset' | 'delete', rows: PriceRow[]) {
  if (!data.value || busy.value || blocked.value || !rows.length) return
  action.value = value; targets.value = rows; actionRevision.value = data.value.configRevision; results.value = []; error.value = ''; stop.value = false; multiplier.value = '1'
}
async function execute() {
  if (busy.value || blocked.value || !action.value || results.value.length || (action.value === 'multiplier' && multiplierBps(multiplier.value) === null)) return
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
      try {
        const result = await updatePricing({ configRevision: actionRevision.value, provider: batch[0]!.provider, models: batch.map(item => item.model), change }, { signal: controller.signal, silent: true })
        if (controller.signal.aborted) return
        actionRevision.value = result.configRevision
        for (const item of batch) { item.status = 'success'; delete selected.value[item.id] }
      } catch (cause) {
        if (controller.signal.aborted) return
        const knownFailure = cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408
        for (const item of batch) { item.status = knownFailure ? 'failed' : 'unknown'; item.message = operationError(cause) }
        if (!knownFailure || (cause instanceof ApiError && cause.status === 409)) { stop.value = true; blocked.value = true; checked.value = false }
      }
    }
  } finally { if (!controller.signal.aborted) { busy.value = false; refresh() } }
}
function checkLatest() { if (busy.value) return; checkRequested = true; checked.value = false; refresh() }
function acknowledge() { if (!checked.value) return; blocked.value = false; checked.value = false; action.value = null; results.value = []; error.value = '' }
function closeAction() { if (!busy.value) action.value = null }
onBeforeRouteLeave(() => !busy.value)
onScopeDispose(() => controller.abort())
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.pricing.title')" :description="t('console.pricing.pageHint')" />
    <p class="faint pr__unit">{{ t('console.pricing.tableUnit') }}</p>
    <UNotice v-if="loadError || error" tone="danger">{{ loadError || error }}</UNotice>
    <UNotice v-if="blocked" tone="warn">{{ t('console.pricing.bulkRecheck') }} <UButton :loading="loading" @click="checkLatest">{{ t('console.group.checkLatest') }}</UButton><UButton v-if="checked" @click="acknowledge">{{ t('console.backup.checked') }}</UButton></UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar><template #filters><UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.pricing.search')" :aria-label="t('console.pricing.search')" clearable><template #icon><Search :size="14" /></template></UInput><USelect v-model="source" :options="['', 'builtin', 'synced', 'manual'].map(value => ({ value, label: t('console.pricing.sources.' + (value || 'all')) }))" :aria-label="t('console.pricing.source')" /></template><template #actions><span class="faint pr__sync">{{ t('console.pricing.lastSync') }} {{ formatDate(data?.syncedAt ?? null) }}</span><UButton :disabled="!data || busy || blocked" @click="syncOpen = true"><template #icon><RefreshCw :size="14" /></template>{{ t('console.pricing.sync') }}</UButton><UButton variant="primary" :disabled="!data || busy || blocked" @click="edit(null)"><template #icon><Plus :size="15" /></template>{{ t('console.pricing.add') }}</UButton></template></ListToolbar></template>
      <template v-if="count" #bulk><BulkBar :count="count" @clear="selected = {}"><UButton size="sm" :disabled="busy || blocked || !data" @click="openAction('multiplier', Object.values(selected))">{{ t('console.pricing.setMultiplier') }}</UButton><UButton size="sm" :disabled="busy || blocked || !data" @click="openAction('reset', Object.values(selected))">{{ t('console.pricing.reset') }}</UButton></BulkBar></template>
      <UTable :columns="columns" :rows="data?.items ?? []" :loading="loading" selectable :selected="selectedIds" :all-selected="allSelected" :some-selected="!!someSelected" @toggle="toggle" @toggle-all="toggleAll" :interactive="false">
        <template #cell-provider="{ row }"><ProviderMark v-if="row.provider === 'openai' || row.provider === 'anthropic'" :provider="row.provider" /><span v-else>{{ row.provider }}</span></template>
        <template #cell-model="{ row }"><div class="pr__m"><span class="mono" :title="row.model">{{ row.model }}</span><EnumChip v-if="row.image" :label="t('console.pricing.bands.image')" /></div></template>
        <template #cell-source="{ row }"><UBadge v-if="row.source === 'manual'" tone="accent">{{ t('console.pricing.sources.' + row.source) }}</UBadge><EnumChip v-else :label="t('console.pricing.sources.' + row.source)" /></template>
        <template #cell-input="{ row }">{{ formatUsd(row.standard?.input ?? null, 'exact') }}</template>
        <template #cell-output="{ row }">{{ formatUsd(row.standard?.output ?? null, 'exact') }}</template>
        <template #cell-cacheRead="{ row }">{{ formatUsd(row.standard?.cacheRead ?? null, 'exact') }}</template>
        <template #cell-cacheWrite="{ row }"><span v-if="row.cacheWritePrices?.unified != null" class="pr__write"><small v-if="row.provider === 'anthropic'" class="faint">{{ t('console.pricing.cacheUnified') }}</small>{{ formatUsd(row.cacheWritePrices.unified, 'exact') }}</span><span v-else-if="row.cacheWritePrices" class="pr__write"><span><small class="faint">{{ t('console.pricing.cache5m') }}</small> {{ formatUsd(row.cacheWritePrices.fiveMinutes, 'exact') }}</span><span><small class="faint">{{ t('console.pricing.cache1h') }}</small> {{ formatUsd(row.cacheWritePrices.oneHour, 'exact') }}</span></span><span v-else>{{ t('common.values.unknown') }}</span></template>
        
        <template #cell-multiplier="{ row }">×{{ formatNumber(row.multiplierBps / 10000) }}</template>
        <template #cell-actions="{ row }"><div class="row-actions"><UIconButton :label="t('console.edit')" size="sm" :tone="ACTION_TONE.edit" :disabled="busy" @click.stop="edit(row)"><Pencil :size="15" /></UIconButton><UIconButton v-if="row.deletable" :label="t('console.delete')" size="sm" :tone="ACTION_TONE.delete" :disabled="busy || blocked" @click.stop="openAction('delete', [row])"><Trash2 :size="15" /></UIconButton><span v-else class="pr__ph" aria-hidden="true" /></div></template>
        <template #empty><UEmpty :title="t('console.pricing.empty')" /></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="loading" /></template>
    </ListPanel>
    <PriceEditor :open="editorOpen" :row="editing" :providers="data?.providers ?? []" :revision="data?.configRevision ?? 0" :initial-provider="provider" @close="editorOpen = false" @saved="refresh" />
    <PriceSyncDialog :open="syncOpen" :provider="provider" @close="syncOpen = false" @saved="refresh" />
    <UDialog :open="!!action" :title="t('console.pricing.actions.' + (action ?? 'reset'))" size="lg" @close="closeAction">
      <UNotice v-if="action === 'delete'" tone="warn">{{ t('console.pricing.deleteHint') }}</UNotice><p>{{ t('console.pricing.selectedCount', { count: targets.length }) }}</p>
      <template v-if="!results.length"><UInput v-if="action === 'multiplier'" v-model="multiplier" unit="×" :aria-label="t('console.pricing.multiplier')" /><p>{{ t(action === 'multiplier' ? 'console.pricing.multiplierHint' : 'console.pricing.resetHint') }}</p><ul><li v-for="row in targets" :key="row.id">{{ row.provider }} · {{ row.model }}</li></ul></template>
      <ol v-else><li v-for="item in results" :key="item.id"><b>{{ item.provider }} · {{ item.model }}</b> — {{ t('console.pricing.results.' + item.status) }}<p v-if="item.message">{{ item.message }}</p></li></ol>
      <template #footer><UButton v-if="busy" @click="stop = true">{{ t('console.pricing.stopAfterCurrent') }}</UButton><UButton v-else @click="closeAction">{{ t('console.close') }}</UButton><UButton v-if="!results.length" :variant="action === 'delete' ? 'danger' : 'primary'" :disabled="action === 'multiplier' && multiplierBps(multiplier) === null" @click="execute">{{ t('console.confirm') }}</UButton></template>
    </UDialog>
  </div>
</template>
<style scoped>
/* 弹窗正文固定最大高度、内部滚动 */
.pr__body { max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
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
