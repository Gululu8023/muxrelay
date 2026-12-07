<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { RefreshCw } from '@lucide/vue'
import { UAreaChart, UDialog, UEmpty, UIconButton, UNotice, UPagination, UProgress, USegmented, UTable, UUnlimited, UValue } from '@/ui'
import type { ChartSeries, TableColumn } from '@/ui'
import { keyBudgetWindows } from './budgetWindows'
import { getKeyStatistics, getKeyModelTotals } from '@/api/modules/keys'
import type { ApiKey, KeyStatisticsPeriod, KeyUsageMetric } from '@/api/modules/keys'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, formatUsd, i18n, t } from '@/i18n'

const props = defineProps<{ keyItem: ApiKey | null }>()
defineEmits<{ close: [] }>()
const period = ref<KeyStatisticsPeriod>('7d'), metric = ref<KeyUsageMetric>('costUsd'), page = ref(1), pageSize = ref(20), anchor = ref(Date.now())
watch([() => props.keyItem?.id, period], () => { anchor.value = Date.now(); page.value = 1 })
watch([metric, pageSize], () => { page.value = 1 })
const { data, loading, error } = useRemoteData(signal => props.keyItem ? getKeyStatistics({
  id: props.keyItem.id, period: period.value, metric: metric.value, asOf: anchor.value, includeModels: true, pageSize: pageSize.value,
}, { signal, silent: true }) : Promise.resolve(null))
const { data: models, loading: pageLoading, error: modelsError } = useRemoteData(signal => {
  if (!props.keyItem) return Promise.resolve(null)
  // 首屏图表与模型页共享一次聚合；后续翻页仍在服务端按完整范围排序。
  if (page.value === 1) return Promise.resolve(data.value?.models ?? null)
  return getKeyModelTotals({ id: props.keyItem.id, period: period.value, asOf: anchor.value, page: page.value, pageSize: pageSize.value, sortBy: metric.value }, { signal, silent: true })
})
const modelsLoading = computed(() => loading.value || pageLoading.value)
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
  return value === null ? t('console.unknown') : metric.value === 'costUsd' ? formatUsd(value) : formatNumber(Number(value))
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
function refresh() { anchor.value = Date.now() }
const limits = computed(() => data.value ? keyBudgetWindows(data.value.budget) : [])
// 纵轴用紧凑记数（1.5M、20K），避免完整千分位数字被绘图区左侧截断。
const compact = (value: number) => new Intl.NumberFormat(i18n.global.locale.value, { notation: 'compact', maximumFractionDigits: 1 }).format(value)
</script>
<template>
  <!--
    布局参照旧版：工具条 → 趋势与限额并排 → 按模型明细。
    合计压成趋势区顶部一行，不再用三张大数字卡；限额独立成栏，标签不折行。
  -->
  <UDialog :open="!!keyItem" :title="t('console.key.statistics.title', { name: keyItem?.name ?? '' })" size="xl" @close="$emit('close')">
    <div class="ks">
      <div class="ks__tools">
        <USegmented v-model="period" :options="periods" :aria-label="t('console.portal.range')" />
        <USegmented v-model="metric" :options="metrics" :aria-label="t('console.key.statistics.metric')" />
        <span v-if="data" class="ks__asof faint">{{ t('console.key.statistics.anchor', { at: formatDate(data.asOf) }) }}</span>
        <UIconButton :label="t('console.refresh')" :disabled="loading || modelsLoading" @click="refresh"><RefreshCw :size="15" :class="{ 'ks__spin': loading || modelsLoading }" /></UIconButton>
      </div>
      <UNotice v-if="error || modelsError" tone="danger">{{ error || modelsError }}</UNotice>
      <div v-if="data" class="ks__top">
        <section class="ks__panel">
          <dl class="ks__sum">
            <div><dt>{{ t('console.portal.requests') }}</dt><dd class="mono">{{ formatNumber(data.totals.requests) }}</dd></div>
            <div><dt>Token</dt><dd class="mono"><UValue :value="data.totals.tokens" :format="formatNumber" /></dd></div>
            <div><dt>{{ t('console.portal.cost') }}</dt><dd class="mono" :title="data.totals.hasMissingCost ? t('console.portal.partialCost') : undefined">{{ data.totals.hasEstimatedCost ? '≈ ' : '' }}{{ formatUsd(data.totals.costUsd) }}<sup v-if="data.totals.hasMissingCost" class="ks__mark">†</sup></dd></div>
          </dl>
          <UAreaChart v-if="chart.length" :series="chart" :labels="data.dates" :height="200" :format-point="pointValue" :format-value="compact" :aria-label="t('console.key.statistics.trend')" />
          <UEmpty v-else :title="t('console.none')" />
          <p v-if="data.totals.hasEstimatedCost || data.totals.hasMissingCost" class="ks__note faint">{{ data.totals.hasMissingCost ? '† ' + t('console.portal.partialCost') : t('console.key.statistics.estimated') }}</p>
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
        <UTable :columns="columns" :rows="rows" :loading="modelsLoading" :interactive="false">
          <template #cell-model="{ row }"><span class="mono">{{ row.model || t('console.unknown') }}</span></template>
          <template #cell-cost="{ row }"><span :title="row.totals.hasMissingCost ? t('console.portal.partialCost') : undefined">{{ row.totals.hasEstimatedCost ? '≈ ' : '' }}{{ formatUsd(row.totals.costUsd) }}{{ row.totals.hasMissingCost ? ' †' : '' }}</span></template>
          <template #cell-requests="{ row }">{{ formatNumber(row.totals.requests) }}</template>
          <template #cell-tokens="{ row }"><UValue :value="row.totals.tokens" :format="formatNumber" /></template>
          <template #cell-activeDays="{ row }">{{ formatNumber(row.activeDays) }}</template>
          <template #cell-peakRequests="{ row }">{{ formatNumber(row.peakRequests) }}</template>
          <template #empty><UEmpty :title="t('console.none')" /></template>
        </UTable>
        <UPagination v-if="(models?.total ?? 0) > pageSize" v-model:page="page" v-model:page-size="pageSize" :sizes="[20, 50, 100]" :total="models?.total ?? 0" :disabled="modelsLoading" />
      </section>
    </div>
  </UDialog>
</template>
<style scoped>
.ks { display: grid; gap: var(--space-4); }
.ks__tools { display: flex; gap: var(--space-2); align-items: center; }
.ks__asof { margin-left: auto; font-size: var(--text-xs); }
.ks__spin { animation: ks-spin 0.8s linear infinite; }
@keyframes ks-spin { to { transform: rotate(360deg); } }
.ks__top { display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(260px, 1fr); gap: var(--space-4); align-items: stretch; }
@container (max-width: 760px) { .ks__top { grid-template-columns: minmax(0, 1fr); } }
.ks__panel { display: grid; align-content: start; gap: var(--space-3); min-width: 0; padding: var(--space-4); border: 1px solid var(--line); border-radius: var(--radius-md); }
.ks__sum { display: flex; flex-wrap: wrap; gap: var(--space-2) var(--space-6); margin: 0; }
.ks__sum dt { font-size: var(--text-xs); color: var(--text-3); }
.ks__sum dd { margin: 2px 0 0; font-size: var(--text-xl); font-weight: 650; color: var(--text); }
.ks__mark { margin-left: 2px; font-size: var(--text-xs); color: var(--text-3); }
.ks__note { margin: 0; font-size: var(--text-xs); }
.ks__limits { gap: var(--space-4); }
.ks__limits h4, .ks__models h4 { margin: 0; font-size: var(--text-md); font-weight: 650; }
.ks__limit { display: grid; gap: 6px; }
.ks__lrow { display: flex; align-items: baseline; justify-content: space-between; gap: var(--space-3); white-space: nowrap; font-size: var(--text-sm); color: var(--text-2); }
.ks__lrow b { color: var(--text); font-weight: 650; }
.ks__reset { font-size: var(--text-xs); }
.ks__models { display: grid; gap: var(--space-2); --table-edge: 0px; }
</style>
