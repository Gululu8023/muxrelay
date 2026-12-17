<script setup lang="ts">
import { computed, shallowRef, watch } from 'vue'
import { RefreshCw } from '@lucide/vue'
import { UAreaChart, UButton, UDialog, UEmpty, UIconButton, UNotice, UPagination, UProgress, USegmented, UTable, UUnlimited, UValue } from '@/ui'
import type { ChartSeries, TableColumn } from '@/ui'
import { keyBudgetWindows } from './budgetWindows'
import { getKeyStatistics, getKeyModelTotals } from '@/api/modules/keys'
import type { ApiKey, KeyStatistics, KeyStatisticsPeriod, KeyUsageMetric } from '@/api/modules/keys'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'
import { fmtCompact } from '@/utils/format'

const props = defineProps<{ keyItem: ApiKey | null }>()
defineEmits<{ close: [] }>()
interface Query {
  period: KeyStatisticsPeriod
  metric: KeyUsageMetric
  page: number
  pageSize: number
  asOf: number
  summary?: KeyStatistics
}
const query = shallowRef<Query>({ period: '7d', metric: 'costUsd', page: 1, pageSize: 20, asOf: Date.now() })
watch(() => props.keyItem?.id, () => {
  const { period, metric, pageSize } = query.value
  query.value = { period, metric, pageSize, page: 1, asOf: Date.now() }
}, { flush: 'sync' })
const { data: result, loading, pending, error, refresh: retry } = useRemoteData(async signal => {
  if (!props.keyItem) return null
  const id = props.keyItem.id, { period, metric, asOf, pageSize, page: requested, summary } = query.value
  const options = { signal, silent: true }
  // 首页与图表共享聚合。翻页复用已显示的汇总，刷新非首页时按新截止时间取齐明细再整体切换。
  const data = summary ?? await getKeyStatistics({ id, period, metric, asOf, includeModels: true, pageSize }, options)
  const page = Math.min(requested, Math.max(1, Math.ceil(data.modelCount / pageSize)))
  const models = page === 1 ? data.models : await getKeyModelTotals({ id, period, asOf: data.asOf, page, pageSize, sortBy: metric }, options)
  return { data, models, query: { period, metric, page, pageSize, asOf: data.asOf } }
}, { key: () => props.keyItem?.id })
const data = computed(() => result.value?.data)
const models = computed(() => result.value?.models)
const shown = computed(() => result.value?.query ?? query.value)
function select(change: Partial<Query>) {
  const { period, metric, pageSize, asOf } = error.value ? shown.value : query.value
  // 同一次换页大小会连发两次更新，只有第一条应从失败前的可见条件重新开始。
  error.value = ''
  query.value = { period, metric, pageSize, asOf, page: 1, ...change }
}
function paginate(page: number) {
  if (!error.value && page === query.value.page) return
  select({ page, summary: data.value })
}
const periods = computed(() => (['7d', '30d'] as const).map(value => ({ value, label: t('console.portal.period.' + value) })))
const metrics = computed(() => (['costUsd', 'tokens', 'requests'] as const).map(value => ({ value, label: t('console.key.statistics.' + value) })))
const colors = ['var(--accent)', 'var(--ok)', 'var(--warn)', 'var(--info)', 'var(--danger)', 'var(--text-3)']
const rawSeries = computed(() => data.value?.series.map(series => {
  const points = new Map(series.points.map(point => [point.date, point.value]))
  return { name: series.model === null ? t('console.key.statistics.otherModels') : series.model || t('console.unknown'), values: data.value!.dates.map(date => points.has(date) ? points.get(date)! : '0') }
}) ?? [])
const chart = computed<ChartSeries[]>(() => rawSeries.value.map((series, index) => ({
  name: series.name, color: colors[index]!, fill: false,
  // 浮点只用于 SVG 坐标；金额提示和表格始终使用服务端十进制文本。
  values: series.values.map(value => value === null ? null : Number(value)),
})))
function pointValue(series: number, point: number) {
  const value = rawSeries.value[series]!.values[point]!
  return value === null ? t('console.unknown') : shown.value.metric === 'costUsd' ? formatUsd(value) : fmtCompact(Number(value))
}
const rows = computed(() => models.value?.items.map(row => ({ ...row, id: row.model })) ?? [])
const columns = computed<TableColumn[]>(() => [
  { key: 'model', label: t('console.portal.model'), width: '230px' },
  { key: 'cost', label: t('console.portal.cost'), width: '160px', kind: 'number' },
  { key: 'requests', label: t('console.portal.requests'), width: '100px', kind: 'number' },
  { key: 'tokens', label: 'Token', width: '110px', kind: 'number' },
  { key: 'activeDays', label: t('console.key.statistics.activeDays'), width: '90px', kind: 'number' },
  { key: 'peakRequests', label: t('console.key.statistics.peak'), width: '100px', kind: 'number' },
])
function refresh() { select({ page: shown.value.page, asOf: Date.now() }) }
const limits = computed(() => data.value ? keyBudgetWindows(data.value.budget) : [])
</script>
<template>
  <!--
    布局参照旧版：工具条 → 趋势与限额并排 → 按模型明细。
    合计压成趋势区顶部一行，不再用三张大数字卡；限额独立成栏，标签不折行。
  -->
  <UDialog :open="!!keyItem" :title="t('console.key.statistics.title', { name: keyItem?.name ?? '' })" size="xl" stable @close="$emit('close')">
    <div class="ks">
      <div class="ks__tools">
        <USegmented :model-value="shown.period" :options="periods" :aria-label="t('console.portal.range')" @update:model-value="period => select({ period, asOf: Date.now() })" />
        <USegmented :model-value="shown.metric" :options="metrics" :aria-label="t('console.key.statistics.metric')" @update:model-value="metric => select({ metric })" />
        <span v-if="data" class="ks__asof faint">{{ t('console.key.statistics.anchor', { at: formatDate(data.asOf) }) }}</span>
        <UIconButton :label="t('console.refresh')" :disabled="pending" @click="refresh"><RefreshCw :size="15" /></UIconButton>
      </div>
      <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="retry">{{ t('console.retry') }}</UButton></UNotice>
      <div v-if="data" class="ks__top">
        <section class="ks__panel">
          <dl class="ks__sum">
            <div><dt>{{ t('console.portal.requests') }}</dt><dd class="mono">{{ formatNumber(data.totals.requests) }}</dd></div>
            <div><dt>Token</dt><dd class="mono"><UValue :value="data.totals.tokens" compact /></dd></div>
            <div><dt>{{ t('console.portal.cost') }}</dt><dd class="mono" :title="data.totals.hasMissingCost ? t('console.portal.partialCost') : undefined">{{ data.totals.hasEstimatedCost ? '≈ ' : '' }}{{ formatUsd(data.totals.costUsd) }}<sup v-if="data.totals.hasMissingCost" class="ks__mark">†</sup></dd></div>
          </dl>
          <UAreaChart v-if="chart.length" :series="chart" :labels="data.dates" :height="200" :format-point="pointValue" :aria-label="t('console.key.statistics.trend')" />
          <UEmpty v-else class="ks__empty" :title="t('console.none')" />
          <p class="ks__note faint"><template v-if="data.totals.hasEstimatedCost || data.totals.hasMissingCost">{{ data.totals.hasMissingCost ? '† ' + t('console.portal.partialCost') : t('console.key.statistics.estimated') }}</template></p>
        </section>
        <section class="ks__panel ks__limits">
          <h4>{{ t('console.key.statistics.limits') }}</h4>
          <div v-for="item in limits" :key="item.label" class="ks__limit">
            <div class="ks__lrow"><span>{{ item.label }}</span><span class="mono"><b>{{ formatUsd(item.used) }}</b><span class="faint"> / </span><template v-if="item.percent !== null">{{ formatUsd(item.limit) }}</template><UUnlimited v-else :size="13" /></span></div>
            <UProgress v-if="item.percent !== null" :value="item.percent" auto />
            <span class="faint ks__reset"><template v-if="item.percent !== null">{{ item.percent }}% · </template>{{ item.reset ? t(item.explicit ? 'console.key.quotaDetails.windowExpires' : 'console.key.resetsAt', { at: formatDate(item.reset) }) : t('console.key.windowNotOpened') }}</span>
          </div>
        </section>
      </div>
      <section class="ks__models">
        <h4>{{ t('console.key.statistics.byModel') }}</h4>
        <UTable :columns="columns" :rows="rows" :loading="loading" :interactive="false">
          <template #cell-model="{ row }"><span class="mono">{{ row.model || t('console.unknown') }}</span></template>
          <template #cell-cost="{ row }"><span :title="row.totals.hasMissingCost ? t('console.portal.partialCost') : undefined">{{ row.totals.hasEstimatedCost ? '≈ ' : '' }}{{ formatUsd(row.totals.costUsd) }}{{ row.totals.hasMissingCost ? ' †' : '' }}</span></template>
          <template #cell-requests="{ row }">{{ formatNumber(row.totals.requests) }}</template>
          <template #cell-tokens="{ row }"><UValue :value="row.totals.tokens" compact /></template>
          <template #cell-activeDays="{ row }">{{ formatNumber(row.activeDays) }}</template>
          <template #cell-peakRequests="{ row }">{{ formatNumber(row.peakRequests) }}</template>
          <template #empty><UEmpty :title="t('console.none')" /></template>
        </UTable>
        <UPagination v-if="models && models.total > 20" :page="shown.page" :page-size="shown.pageSize" :sizes="[20, 50, 100]" :total="models.total" :disabled="pending" @update:page="paginate" @update:page-size="pageSize => select({ pageSize })" />
      </section>
    </div>
  </UDialog>
</template>
<style scoped>
.ks { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--space-4); }
.ks__tools { display: flex; flex-wrap: wrap; gap: var(--space-2); align-items: center; }
.ks__asof { margin-left: auto; font-size: var(--text-xs); }
.ks__top { display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(260px, 1fr); gap: var(--space-4); align-items: stretch; }
@container (max-width: 760px) { .ks__top { grid-template-columns: minmax(0, 1fr); } }
.ks__panel { display: grid; align-content: start; gap: var(--space-3); min-width: 0; padding: var(--space-4); border: 1px solid var(--line); border-radius: var(--radius-md); }
.ks__sum { display: flex; flex-wrap: wrap; gap: var(--space-2) var(--space-6); margin: 0; }
.ks__sum dt { font-size: var(--text-xs); color: var(--text-3); }
.ks__sum dd { margin: 2px 0 0; font-size: var(--text-xl); font-weight: 650; color: var(--text); }
.ks__mark { margin-left: 2px; font-size: var(--text-xs); color: var(--text-3); }
/* 空态保留 200px 绘图区、22px 横轴和一行费用说明，模型明细不会随趋势清空而上移。 */
.ks__empty { min-height: 222px; align-content: center; }
.ks__note { margin: 0; font-size: var(--text-xs); min-height: 1lh; }
.ks__limits { gap: var(--space-4); }
.ks__limits h4, .ks__models h4 { margin: 0; font-size: var(--text-md); font-weight: 650; }
.ks__limit { display: grid; gap: 6px; }
.ks__lrow { display: flex; align-items: baseline; justify-content: space-between; gap: var(--space-3); white-space: nowrap; font-size: var(--text-sm); color: var(--text-2); }
.ks__lrow b { color: var(--text); font-weight: 650; }
.ks__reset { font-size: var(--text-xs); }
.ks__models { display: grid; gap: var(--space-2); --table-edge: 0px; }
</style>
