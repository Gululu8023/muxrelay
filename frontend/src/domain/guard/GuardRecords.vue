<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { Search } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { UButton, UEmpty, UInput, UNotice, UPagination, USelect, UTable, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardRecordPage, getGuardRules } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useGuardState, actionLabel, actionTone } from './state'
import { t, formatDate, formatNumber } from '@/i18n'
import StatusText from '@/domain/shared/StatusText.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import GuardRecordDialog from './GuardRecordDialog.vue'
const state = useGuardState(), route = useRoute()
const search = usePageState('guard.records.search', ''), action = usePageState('guard.records.action', ''), mode = usePageState('guard.records.mode', ''), category = usePageState('guard.records.category', '')
if (typeof route.query.q === 'string') search.value = route.query.q
else if (typeof route.query.requestId === 'string') search.value = route.query.requestId
if (typeof route.query.q === 'string' || typeof route.query.requestId === 'string') { action.value = ''; mode.value = ''; category.value = '' }
if (route.query.action === 'missing') { search.value = ''; action.value = 'missing'; mode.value = ''; category.value = '' }
const page = usePageState('guard.records.page', 1), pageSize = usePageState('guard.records.size', 20), selected = ref<string | null>(null), position = ref(0), pendingPosition = ref<number | null>(null)
usePageScope('guard.records', () => JSON.stringify([state.scope.value, route.query.q, route.query.requestId, route.query.action, route.query.start, route.query.end, route.query.at]), page)
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
const recordRange = computed(() => {
  if (route.query.action === 'missing' && typeof route.query.start === 'string' && typeof route.query.end === 'string' && Number.isFinite(Date.parse(route.query.start)) && Number.isFinite(Date.parse(route.query.end)) && Date.parse(route.query.start) < Date.parse(route.query.end)) return { ...state.query.value, start: route.query.start, end: route.query.end }
  const at = typeof route.query.at === 'string' ? Date.parse(route.query.at) : NaN
  // 从历史请求定位审查记录时使用请求发生时间，不受管理页默认近 24 小时限制。
  return searchQuery.value === route.query.q && Number.isFinite(at)
    ? { ...state.query.value, start: new Date(at - 1000).toISOString(), end: new Date(at + 1000).toISOString() } : state.query.value
})
watch([searchQuery, action, mode, category, pageSize, () => state.scope.value], () => { page.value = 1; selected.value = null; pendingPosition.value = null }, { flush: 'sync' })
const { data, loading, error, refresh } = useRemoteData(signal => getGuardRecordPage({ ...recordRange.value, page: page.value, pageSize: pageSize.value, requestId: searchQuery.value.trim() || undefined, action: action.value || undefined, mode: mode.value || undefined, category: category.value || undefined }, { signal, silent: true }), { cache: 'guard.records', key: () => JSON.stringify([state.scope.value, searchQuery.value, action.value, mode.value, category.value, page.value, pageSize.value, route.query.at, route.query.start, route.query.end]) })
const { data: catalog, error: catalogError } = useRemoteData(signal => getGuardRules({ page: 1, pageSize: 1 }, { signal, silent: true }), { cache: 'guard.catalog', key: () => 'categories' })
const rows = computed(() => data.value?.items.map(row => ({ ...row, id: row.requestId })) ?? [])
const total = ref(0)
// 缓存在注册监听前已恢复；立即同步详情总数，换页加载时仍保留上次总数。
watch(data, value => { if (value) total.value = value.total }, { immediate: true })
const columns = computed<TableColumn[]>(() => [
  { key: 'startedAt', label: t('console.guard.time'), width: '190px', nowrap: true, kind: 'time' },
  { key: 'key', label: t('console.guard.key'), width: '14%' }, { key: 'model', label: t('console.guard.model'), width: '18%' },
  { key: 'mode', label: t('console.guard.fields.mode'), width: '72px' }, { key: 'action', label: t('console.guard.disposition'), width: '150px' },
  { key: 'score', label: t('console.guard.score'), width: '64px', kind: 'number' }, { key: 'category', label: t('console.guard.ruleFields.category'), width: '14%' },
  { key: 'coverage', label: t('console.guard.coverageLabel'), width: '80px' }, { key: 'upstream', label: t('console.guard.upstreamPolicy'), width: '12%' },
])
function open(id: string) { selected.value = id; position.value = rows.value.findIndex(row => row.requestId === id) }
function navigate(offset: number) {
  if (loading.value) return
  const target = position.value + offset
  if (target >= 0 && target < rows.value.length) { position.value = target; selected.value = rows.value[target]!.requestId }
  else if (offset < 0 && page.value > 1) { pendingPosition.value = pageSize.value - 1; page.value-- }
  else if (offset > 0 && page.value * pageSize.value < (data.value?.total ?? 0)) { pendingPosition.value = 0; page.value++ }
}
watch(data, value => { if (value && pendingPosition.value !== null) { position.value = Math.min(pendingPosition.value, value.items.length - 1); selected.value = value.items[position.value]?.requestId ?? null; pendingPosition.value = null } })
</script>
<template>
  <UNotice v-if="error || catalogError" tone="danger">{{ error || catalogError }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
  <ListPanel>
    <template #toolbar><ListToolbar><template #filters>
      <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.guard.requestId')" :aria-label="t('console.guard.requestId')" mono clearable><template #icon><Search :size="14" /></template></UInput>
      <USelect v-model="action" :options="['', 'block', 'warn', 'allow', 'coverage_error', 'unavailable', 'cancelled', 'disabled', 'missing'].map(value => ({ value, label: value ? actionLabel(value) : t('console.guard.allActions') }))" :aria-label="t('console.guard.disposition')" />
      <USelect v-model="mode" :options="['', 'enforce', 'observe'].map(value => ({ value, label: value ? t('console.guard.mode.' + value) : t('console.guard.allModes') }))" :aria-label="t('console.guard.fields.mode')" />
      <USelect v-model="category" :options="[{ label: t('console.guard.allCategories'), value: '' }, ...(catalog?.categories ?? []).map(value => ({ value, label: value }))]" :aria-label="t('console.guard.ruleFields.category')" />
    </template></ListToolbar></template>
    <UTable :columns="columns" :rows="rows" :loading="loading" @row-click="row => open(row.requestId)">
      <template #cell-startedAt="{ row }"><span class="mono muted">{{ formatDate(row.startedAt) }}</span></template>
      <template #cell-key="{ row }">{{ row.clientKeyName ?? row.clientKeyId }}</template>
      <template #cell-model="{ row }"><div class="grs__model"><ProviderMark :provider="row.protocol ?? 'unknown'" :label="false" /><span class="mono">{{ row.model ?? '—' }}</span></div></template>
      <template #cell-mode="{ row }"><span class="muted">{{ row.assessment ? t('console.guard.mode.' + row.assessment.mode) : '—' }}</span></template>
      <template #cell-action="{ row }"><div class="grs__act"><StatusText :tone="actionTone[row.assessment?.action ?? 'missing']">{{ actionLabel(row.assessment?.action) }}</StatusText><span v-if="row.assessment?.mode === 'observe' && row.assessment.wouldAction !== 'allow'" class="faint grs__would">{{ t('console.guard.v0c544fef08') }}{{ actionLabel(row.assessment.wouldAction) }}</span></div></template>
      <template #cell-score="{ row }"><span class="mono">{{ row.assessment ? formatNumber(row.assessment.decisionScore) : '—' }}</span></template>
      <template #cell-category="{ row }"><UValue :value="row.assessment?.categoryNames.join(', ') || null" :unknown-hint="t('console.guard.v692bf9768a')" /></template>
      <template #cell-coverage="{ row }"><span :class="row.assessment?.coverage === 'complete' ? 'muted' : 'grs__warn'">{{ row.assessment ? t('console.guard.coverage.' + row.assessment.coverage) : '—' }}</span></template>
      <template #cell-upstream="{ row }"><span v-if="row.assessment?.upstreamPolicy" class="mono">{{ row.assessment.upstreamPolicy.code }}</span><span v-else class="faint">—</span></template>
      <template #empty><UEmpty :title="t('console.guard.noRecords')" :hint="t('console.guard.v6af921b1bd')" /></template>
    </UTable>
    <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="loading" /></template>
  </ListPanel>
  <GuardRecordDialog :request-id="selected" :index="(page - 1) * pageSize + position" :total="total" :navigation-loading="loading" :navigation-error="error" @retry-navigation="refresh" @close="selected = null; pendingPosition = null" @prev="navigate(-1)" @next="navigate(1)" />
</template>
<style scoped>
.grs__model { display: flex; align-items: center; gap: 8px; }
.grs__act { display: flex; align-items: center; gap: 6px; }
.grs__would { font-size: var(--text-xs); }
.grs__warn { color: var(--warn); }
</style>
