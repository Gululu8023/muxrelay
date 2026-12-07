<script setup lang="ts">
import { Activity, Boxes, CircleCheck, Timer } from '@lucide/vue'
import { computed } from 'vue'
import type { UsageInsightsOverviewResponse } from '@/api/modules/usage'
import StatTile from '@/domain/dashboard/StatTile.vue'
import { statDelta } from '@/domain/dashboard/statDelta'
import { METRIC_HUE } from '@/domain/shared/metricHue'
import CardRow from '@/patterns/CardRow.vue'
import { formatUsd, t } from '@/i18n'
import { fmtCompact } from '@/utils/format'
import { milliseconds, percent } from './requestColumns'
const props = defineProps<{ data?: UsageInsightsOverviewResponse, loading?: boolean }>()
const unpriced = computed(() => props.data ? props.data.cost.coverage.partial + props.data.cost.coverage.unknown : null)
const token = (field: 'input' | 'output' | 'cachedInput' | 'total') => {
  const cost = props.data?.cost
  const key = { input: 'inputTokens', output: 'outputTokens', cachedInput: 'cachedInputTokens', total: 'totalTokens' } as const
  return cost?.tokenObservations[field] ? fmtCompact(cost[key[field]]) : null
}
</script>
<template>
  <CardRow cols="repeat(4, minmax(0, 1fr))" class="rq__kpis" role="group" :aria-label="t('console.requests.vc75cd6f7dc')">
    <StatTile :label="t('console.requests.diagnosticColumns.requestCount')" :icon="Activity" :hue="METRIC_HUE.requests" :delta="statDelta(data?.comparison?.requestsPercent, '%', 'up')" :value="data?.health.totalRequests" :format="fmtCompact" :loading="loading" :foot="[{ label: t('console.requests.results.retried'), value: data ? fmtCompact(data.health.featureCounts.retried ?? 0) : null }]" />
    <StatTile :label="t('common.v47d2ca1352')" :icon="CircleCheck" :hue="METRIC_HUE.success" :delta="statDelta(data?.comparison?.successPoints, 'pt', 'up')" :value="data ? percent(data.health.successRate) : null" :loading="loading" :note="t('console.requests.successRule')" :foot="[{ label: t('console.requests.outcomes.failed'), value: data ? fmtCompact(data.health.failedRequests) : null, tone: data?.health.failedRequests ? 'danger' : undefined }, { label: t('console.requests.outcomes.incomplete'), value: data ? fmtCompact(data.health.incompleteRequests) : null, tone: data?.health.incompleteRequests ? 'warn' : undefined }]" />
    <StatTile :label="t('common.vb9f63682be')" :icon="Timer" :hue="METRIC_HUE.latency" :delta="statDelta(data?.comparison?.firstTokenPercent, '%', 'down')" :value="data ? milliseconds(data.performance.firstTokenP50Ms) : null" :loading="loading" :note="t('console.requests.completedOnly')" :unknown-hint="t('console.requests.noLatency')" :foot="[{ label: t('console.portal.duration') + ' P50', value: data?.performance.latencyP50Ms == null ? null : milliseconds(data.performance.latencyP50Ms) }, { label: 'P95', value: data?.performance.latencyP95Ms == null ? null : milliseconds(data.performance.latencyP95Ms) }]" />
    <StatTile :label="t('console.requests.tokensCost')" :icon="Boxes" :hue="METRIC_HUE.tokens" :delta="statDelta(data?.comparison?.tokensPercent, '%', 'up')" :value="token('total')" :loading="loading" :note="data ? t('console.requests.costRule', { ...data.cost.coverage }) : undefined" :foot="[{ label: t('console.dashboard.tabs.cost'), value: data ? formatUsd(data.cost.estimatedCost) : null, tone: unpriced ? 'warn' : undefined }, { label: t('console.requests.columns.cacheHitRate'), value: data?.cost.tokenObservations.cachedInput && data.cost.tokenObservations.input ? percent(data.cost.cachedTokenRate) : null }]" />
  </CardRow>
</template>
<style scoped>.rq__kpis { gap: var(--space-3); }</style>
