<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UCard, UEmpty, UNotice, USegmented, UTable, UValue, UPagination } from '@/ui'
import type { TableColumn } from '@/ui'
import { getUsageRecordInsightsDiagnostics } from '@/api/modules/usage'
import type { UsageRangeQuery, UsageDiagnosticSort } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatUsd, t } from '@/i18n'
import { fmtMs, fmtPercent } from '@/utils/format'
export type Dimension = 'model' | 'account' | 'key' | 'endpoint' | 'upstream' | 'transport' | 'source'
const props = defineProps<{ query: UsageRangeQuery, resourceKey: string, selected?: { dim: Dimension, id: string } | null }>()
const emit = defineEmits<{ pick: [dim: Dimension, id: string, label: string] }>()
const PAGE_SIZE = 20
const page = ref(1)
const dim = ref<Dimension>('model'), sortKey = ref('count'), sortDir = ref<'asc' | 'desc'>('desc')
const DIMS = computed(() => [
  { label: t('console.requests.dimensions.model'), value: 'model' }, { label: t('console.requests.dimensions.account'), value: 'account' }, { label: t('console.requests.dimensions.apiKey'), value: 'key' }, { label: t('console.requests.fields.route'), value: 'endpoint' },
  { label: t('console.requests.va9ab292ea9'), value: 'upstream' }, { label: t('console.requests.dimensions.transport'), value: 'transport' }, { label: t('console.requests.v6c57b94a2d'), value: 'source' },
])
const queryScope = () => props.resourceKey
watch([dim, sortKey, sortDir, queryScope], () => { page.value = 1 })
const sortFields: Record<string, UsageDiagnosticSort> = { label: 'name', count: 'requestCount', errors: 'errorCount', ttft: 'firstText', p95: 'latencyP95', retries: 'retryCount', cost: 'cost' }
const { data, loading, error, refresh } = useRemoteData(signal => getUsageRecordInsightsDiagnostics({ ...props.query,
  dimension: dim.value === 'key' ? 'apiKey' : dim.value === 'upstream' ? 'provider' : dim.value,
   currentPage: page.value, pageSize: PAGE_SIZE, sort: sortFields[sortKey.value]!, direction: sortDir.value }, { signal, silent: true }), { key: () => JSON.stringify([queryScope(), dim.value, sortKey.value, sortDir.value, page.value]) })
// 分组数收缩时回到有效页，避免单页分页栏隐藏后仍停留在空的旧页。
watch(data, value => {
  if (!value) return
  const lastPage = Math.max(1, Math.ceil(value.totalGroups / PAGE_SIZE))
  if (page.value > lastPage) page.value = lastPage
})
const table = computed(() => (data.value?.items ?? []).map(item => ({ id: item.key,
  label: dim.value === 'transport' ? t('console.requests.transports.' + item.key) : dim.value === 'source' ? t('console.requests.origins.' + item.key) : item.name,
  count: item.requestCount, share: item.requestShare * 100, errors: item.errorCount, ttft: item.firstTextP95Ms, firstTextCount: item.firstTextCount,
  p95: item.latencyP95Ms, retries: item.retryCount, cost: item.estimatedCost === null ? null : formatUsd(item.estimatedCost) })))
const columns = computed<TableColumn[]>(() => [
  { key: 'label', label: t('console.guard.ruleFields.name'), sortable: true },
  { key: 'count', label: t('console.requests.vcd8d5c8978'), width: '116px', kind: 'number', sortable: true },
  { key: 'errors', label: t('console.requests.columns.error'), width: '68px', kind: 'number', sortable: true },
  { key: 'ttft', label: t('console.requests.firstTextP95'), width: '88px', kind: 'number', sortable: true },
  { key: 'p95', label: 'P95', width: '76px', kind: 'number', sortable: true },
  { key: 'retries', label: t('console.retry'), width: '64px', kind: 'number', sortable: true },
  { key: 'cost', label: t('console.dashboard.tabs.cost'), width: '80px', kind: 'number', sortable: true },
])
function onSort(key: string) {
  if (sortKey.value === key) sortDir.value = sortDir.value === 'asc' ? 'desc' : 'asc'
  else { sortKey.value = key; sortDir.value = key === 'label' ? 'asc' : 'desc' }
}
</script>

<template>
  <UCard :title="t('console.requests.hotspots')" :description="t('console.requests.vf9ba1ee375')" class="hp">
    <template #actions><USegmented v-model="dim" size="sm" :aria-label="t('console.requests.v4e939222df')" :options="DIMS" /></template>
    <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <UTable :loading="loading" :columns="columns" :rows="table" :sort-key="sortKey" :sort-dir="sortDir" class="hp__t" @sort="onSort" @row-click="r => emit('pick', dim, r.id, r.label)">
      <template #cell-label="{ row }"><span :class="{ mono: dim === 'model' || dim === 'endpoint', 'is-sel': selected?.dim === dim && selected.id === row.id }">{{ row.label }}</span></template>
      <template #cell-count="{ row }"><span class="mono">{{ row.count }}</span> <span class="faint mono">{{ fmtPercent(row.share, 0) }}</span></template>
      <template #cell-errors="{ row }"><span class="mono" :class="{ bad: row.errors > 0 }">{{ row.errors }}</span></template>
      <template #cell-ttft="{ row }"><UValue :value="row.ttft" :format="fmtMs" :title="t('console.requests.firstTextSamples', { count: row.firstTextCount })" /></template>
      <template #cell-p95="{ row }"><UValue :value="row.p95" :format="fmtMs" /></template>
      <template #cell-retries="{ row }"><span class="mono">{{ row.retries }}</span></template>
      <template #cell-cost="{ row }"><UValue :value="row.cost" :unknown-hint="t('common.vbf282059b8')" /></template>
      <template #empty><UEmpty :title="t('console.requests.v0108eb60ba')" :hint="dim === 'source' ? t('console.requests.v1559fce176') : t('console.requests.vad75c909e9')" /></template>
    </UTable>
    <UPagination v-if="(data?.totalGroups ?? 0) > PAGE_SIZE" v-model:page="page" :page-size="PAGE_SIZE" :sizes="[PAGE_SIZE]" :total="data?.totalGroups ?? 0" :disabled="loading" />
  </UCard>
</template>

<style scoped>
.hp :deep(.u-card__body) { padding: 0; }
.hp__t :deep(tbody td) { height: 40px; }
.bad { color: var(--danger); font-weight: 650; }
.is-sel { color: var(--accent-text); font-weight: 650; }
</style>
