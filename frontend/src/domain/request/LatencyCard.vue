<script setup lang="ts">
import { computed, ref } from 'vue'
import { UAreaChart, UCard, USegmented, USkeleton, UEmpty } from '@/ui'
import ChartSummary from '@/patterns/ChartSummary.vue'
import type { SummaryItem } from '@/patterns/ChartSummary.vue'
import type { ChartSeries } from '@/ui'
import type { UsageOverviewPerformance } from '@/api/modules/usage'
import { formatNumber, t } from '@/i18n'
import { milliseconds } from './requestColumns'
const props = defineProps<{ data?: UsageOverviewPerformance, loading?: boolean }>()
const view = ref<'latency' | 'firstText' | 'throughput' | 'load'>('latency')
const series = computed<ChartSeries[]>(() => {
  const points = props.data?.points ?? []
  if (view.value === 'throughput') return [{ name: 'P50 · Token/s', color: 'var(--accent)', values: points.map(p => p.outputThroughputP50) }]
  if (view.value === 'load') return [{ name: t('console.requests.averageConcurrency'), color: 'var(--accent)', values: points.map(p => p.load.averageConcurrency) }, { name: t('console.requests.peakConcurrency'), color: 'var(--warn-solid)', values: points.map(p => p.load.peakConcurrency) }]
  const prefix = view.value
  return (['P50', 'P95', 'P99'] as const).map((q, i) => ({ name: q, color: ['var(--accent)', 'var(--warn-solid)', 'var(--danger-solid)'][i]!, values: points.map(p => p[(prefix + q + 'Ms') as 'latencyP50Ms']), fill: i === 0 }))
})

const showQ=computed(()=>view.value==='latency'||view.value==='firstText')
const summary = computed<SummaryItem[]>(() => {
  const d = props.data
  if (view.value === 'load') return [{ key: 'avg', label: t('console.requests.averageConcurrency'), color: 'var(--accent)', value: d ? formatNumber(d.load.averageConcurrency) : null }, { key: 'peak', label: t('console.requests.peakConcurrency'), color: 'var(--warn-solid)', value: d ? formatNumber(d.load.peakConcurrency) : null }, { key: 'note', label: t('console.requests.scopeLoad'), value: '' }]
  if (view.value === 'throughput') return [{ key: 'speed', label: 'P50 · Token/s', color: 'var(--accent)', value: d?.outputThroughputP50 == null ? null : formatNumber(d.outputThroughputP50) }]
  return ['P50','P95','P99'].map((key, i) => ({ key, label: key, color: series.value[i]!.color, hint: i === 0 ? t('console.requests.percentileHint') : undefined, value: d?.[(view.value + key + 'Ms') as 'latencyP50Ms'] == null ? null : milliseconds(d[(view.value + key + 'Ms') as 'latencyP50Ms']) }))
})
// The server labels use deployment time and remain compact enough for chart ticks.
const labels=computed(()=>props.data?.points.map(point=>point.label)??[])
const fmt=computed(()=>showQ.value?milliseconds:formatNumber)
</script>
<template>
  <UCard :title="t('console.requests.ve23002f9b1')" :description="view === 'throughput' ? t('console.requests.throughputHint') : view === 'firstText' ? t('console.requests.firstTextSamples', { count: data?.firstTextCount ?? 0 }) : t('console.requests.completedOnly')">
    <template #actions>
      <USegmented v-model="view" size="sm" :aria-label="t('console.requests.vc51ab9bc65')" :options="[{ label: t('console.portal.duration'), value: 'latency' }, { label: t('console.requests.columns.firstText'), value: 'firstText' }, { label: t('console.requests.va918a345eb'), value: 'throughput' }, { label: t('console.requests.vdccf0e3078'), value: 'load' }]" />
    </template>
    <ChartSummary :items="summary" />
    <USkeleton v-if="loading" width="100%" height="200px" />
    <UEmpty v-else-if="view !== 'load' && series.every(s => s.values.every(v => v == null))" :title="t('console.requests.noLatency')" :hint="t('console.requests.noLatencyHint')" />
    <UAreaChart v-else :series="series" :labels="labels" :format-axis="showQ ? milliseconds : undefined" :format-value="fmt" :height="200" fill />
  </UCard>
</template>
<style scoped>
:deep(.u-card__body) { display: flex; flex-direction: column; }
</style>
