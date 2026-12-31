<script setup lang="ts">
import { computed } from 'vue'
import { Info } from '@lucide/vue'
import { UButton, UNotice } from '@/ui'
import type { UsageListRecord } from '@/api/modules/usage'
import { useUsageDetail } from './useUsageDetails'
import { t } from '@/i18n'
import { milliseconds, requestTimingRows } from './requestColumns'

const props = defineProps<{ row: UsageListRecord }>()
// 浮层展开后才读取历史上下文，关闭时取消；列表加载不逐条请求详情。
const { data, loading, error, refresh } = useUsageDetail(() => props.row.id)
const total = computed(() => data.value?.latencyMs ?? props.row.latencyMs)
const firstText = computed(() => (data.value ?? props.row).latencyDetails?.firstTextMs)
// 与性能统计共用已终结请求的平均输出速率，完整请求耗时包含等待与思考，不扣除首字时间。
const rate = computed(() => {
  const record = data.value ?? props.row
  if (record.logicalOutcome === 'running' || record.completedAt == null) return null
  const duration = record.latencyMs
  const output = record.tokenDetails.outputTokens
  return duration != null && duration > 0 && output != null && output > 0 ? output * 1000 / duration : null
})

// 首字已在顶部摘要，不在分组里重复；分组只是阅读顺序，不表示阶段首尾相接。
const GROUPS = [
  { key: 'gateway', timings: ['gatewayPreparationMs', 'keyQueueWaitMs', 'admissionDecisionMs'] },
  { key: 'schedule', timings: ['accountSelectionWaitMs', 'lastAccountSelectionMs', 'lastAccountQueueWaitMs', 'transportDecisionWaitMs'] },
  { key: 'upstream', timings: ['wsConnectMs', 'upstreamHeadersMs', 'firstEventMs', 'firstReasoningMs', 'firstTokenLatencyMs', 'upstreamResponseMs'] },
  { key: 'reported', timings: ['upstreamApiOverheadMs', 'upstreamEngineMs', 'openaiProcessingMs'] },
] as const
const timings = computed(() => requestTimingRows(data.value ?? props.row, data.value?.executionContext))
const groups = computed(() => {
  const byKey = new Map(timings.value.map(row => [row.key, row]))
  const recorded = timings.value.filter(row => row.key !== 'firstTextMs' && row.value != null).map(row => row.value!)
  // 各阶段起点不同且可能早于总耗时起点，条形只按「相对最长者」比例绘制，不做堆叠或首尾拼接。
  const scale = Math.max(total.value ?? 0, ...recorded, 1)
  return GROUPS.map(group => ({
    key: group.key,
    rows: group.timings.map(key => byKey.get(key)!).filter(row => row.value != null).map(row => ({ ...row, pct: Math.max(2, row.value! / scale * 100) })),
  })).filter(group => group.rows.length)
})
const missing = computed(() => timings.value.filter(row => row.key !== 'firstTextMs' && row.value == null).map(row => row.label))
</script>

<template>
  <div class="rl">
    <header class="rl__head">
      <b>{{ t('console.requests.history.latencyDetails') }}</b>
      <span class="rl__info" :title="t('console.requests.phaseCoverage')"><Info :size="13" /></span>
    </header>
    <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <dl class="rl__kpi">
      <div><dt>{{ t('console.requests.columns.firstText') }}</dt><dd class="mono">{{ milliseconds(firstText) }}</dd></div>
      <div :title="t('console.requests.throughputHint')"><dt>{{ t('console.requests.metrics.throughput') }}</dt><dd class="mono">{{ rate == null ? '—' : rate.toFixed(1) }}<small v-if="rate != null"> tok/s</small></dd></div>
      <div><dt>{{ t('console.requests.metrics.latency') }}</dt><dd class="mono">{{ milliseconds(total) }}</dd></div>
    </dl>
    <p v-if="loading" class="faint">{{ t('console.loading') }}</p>
    <template v-else>
      <section v-for="group in groups" :key="group.key" class="rl__group" :title="t('console.requests.timingBarHint')">
        <h5>{{ t('console.requests.timingGroups.' + group.key) }}</h5>
        <div v-for="phase in group.rows" :key="phase.key" class="rl__row">
          <span class="rl__label">{{ phase.label }}</span>
          <span class="rl__bar"><i :style="{ width: `${phase.pct}%` }" /></span>
          <span class="mono">{{ milliseconds(phase.value) }}</span>
        </div>
      </section>
      <p v-if="missing.length" class="rl__missing" :title="missing.join('、')">{{ t('console.requests.notCollected', { count: missing.length }) }}</p>
    </template>
  </div>
</template>

<style scoped>
.rl { display: grid; gap: var(--space-3); width: 380px; max-width: 100%; font-size: var(--text-sm); user-select: text; }
.rl__head { display: flex; align-items: center; gap: 6px; }
.rl__info { display: inline-flex; color: var(--text-3); cursor: pointer; }
.rl__info:hover { color: var(--text-2); }
.rl__kpi { margin: 0; display: grid; grid-template-columns: repeat(3, 1fr); gap: 1px; overflow: hidden; border-radius: var(--radius-md); background: var(--line); }
.rl__kpi div { display: grid; gap: 2px; padding: var(--space-2) var(--space-3); background: var(--surface-2); }
.rl__kpi dt { font-size: var(--text-xs); color: var(--text-3); }
.rl__kpi dd { margin: 0; font-size: var(--text-md); font-weight: 650; color: var(--text); white-space: nowrap; }
.rl__kpi small { font-size: var(--text-xs); font-weight: 500; color: var(--text-3); }
.rl__group { display: grid; gap: 5px; }
.rl__group h5 { margin: 0; font-size: var(--text-xs); font-weight: 600; color: var(--text-3); }
.rl__row { display: grid; grid-template-columns: minmax(0, 1fr) 72px 56px; align-items: center; gap: var(--space-3); color: var(--text-2); }
.rl__label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.rl__row > .mono { text-align: right; color: var(--text); }
.rl__bar { height: 6px; border-radius: var(--radius-pill); background: var(--progress-track); overflow: hidden; }
.rl__bar i { display: block; height: 100%; border-radius: inherit; background: var(--info-solid); }
.rl__missing { margin: 0; padding-top: var(--space-2); border-top: 1px solid var(--line); font-size: var(--text-xs); color: var(--text-3); cursor: pointer; }
</style>
