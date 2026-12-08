<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { UCard, UValue } from '@/ui'
import type { DashboardHealthTimeline, DashboardHealthStatus } from '@/api/modules/dashboard'
import { formatDate, t } from '@/i18n'
import { fmtClock, fmtPercent } from '@/utils/format'
const props = defineProps<{ data?: DashboardHealthTimeline, asOf?: string, loading?: boolean }>()
const router = useRouter()
const HEALTH_BUCKET_MIN = 15
const empty = computed(() => !props.data)
const META = computed<Record<DashboardHealthStatus, { label: string, color: string, text: string }>>(() => ({
  stable: { label: t('console.dashboard.healthStates.stable'), color: 'var(--ok-solid)', text: 'var(--ok)' },
  low_sample: { label: t('console.dashboard.healthStates.low_sample'), color: 'color-mix(in srgb, var(--ok-solid) 45%, var(--surface-2))', text: 'var(--ok)' },
  unstable: { label: t('console.dashboard.healthStates.unstable'), color: 'var(--warn-solid)', text: 'var(--warn)' },
  unavailable: { label: t('console.dashboard.healthStates.unavailable'), color: 'var(--danger-solid)', text: 'var(--danger)' },
  no_data: { label: t('console.dashboard.healthStates.no_data'), color: 'var(--line)', text: 'var(--text-3)' },
  future: { label: t('console.dashboard.healthStates.future'), color: 'var(--line)', text: 'var(--text-3)' },
}))
const blocks = computed(() => (props.data?.points ?? []).map(point => {
  // failedRequests 已排除调用方错误；流中断仍属于服务未完成，不得计作成功。
  const serviceFailed = point.failedRequests + point.incompleteRequests
  const samples = point.successRequests + serviceFailed
  const start = Date.parse(point.bucketStart)
  return { label: point.time, state: point.status, start, end: start + HEALTH_BUCKET_MIN * 60_000, samples, success: point.successRequests,
    serviceFailed, clientCancelled: point.cancelledRequests, callerError: point.callerErrorRequests,
    availability: samples ? point.successRequests / samples * 100 : null }
}))
type Block = typeof blocks.value[number]
const rate = computed(() => {
  const data = props.data
  if (!data) return null
  const samples = data.successRequests + data.failedRequests + data.incompleteRequests
  return samples ? data.successRequests / samples * 100 : null
})
const stateOf = (block: Block) => block.state
const clickable = (block: Block) => block.samples > 0
const hover = ref<number | null>(null)
watch(() => props.data, () => { hover.value = null })
const pos = ref({ top: 0, left: 0, below: false })
const CARD_W = 280
function enter(i: number, event: MouseEvent | FocusEvent) {
  hover.value = i
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
  const below = rect.top < 230
  pos.value = { top: below ? rect.bottom + 8 : rect.top - 8, left: Math.min(Math.max(8, rect.left + rect.width / 2 - CARD_W / 2), window.innerWidth - CARD_W - 8), below }
}
const cur = computed(() => hover.value == null ? null : blocks.value[hover.value] ?? null)
function open(block: Block) {
  // 服务端时间线桶边界直接传给请求列表，避免浏览器时区或日界重新分桶。
  // 当前桶下钻截止本次观测锚点，完整桶边界仍用于当前格高亮。
  const end = props.asOf ? Math.min(block.end, Date.parse(props.asOf)) : block.end
  if (clickable(block)) void router.push({ path: '/requests', query: { window: String(block.start), windowEnd: String(end) } })
}
</script>

<template>
  <UCard :title="t('console.dashboard.healthTimeline')" :description="t('console.dashboard.timelineHint', { at: asOf ? formatDate(asOf) : '—', minutes: HEALTH_BUCKET_MIN })">
    <template #actions>
      <div class="ht__legend"><span v-for="(m, k) in META" :key="k"><i :style="{ background: m.color }" />{{ m.label }}</span></div>
      <b class="mono ht__rate"><UValue :value="empty ? null : rate" :format="v => fmtPercent(v, 1)" /></b>
    </template>
    <div class="ht__bar" :class="{ 'is-hovering': hover != null }" role="list" :aria-label="t('console.dashboard.healthTimeline')">
      <button
        v-for="(b, i) in blocks" :key="i" type="button" role="listitem" class="ht__cell"
        :class="{ 'is-on': hover === i, 'is-live': asOf != null && b.start <= Date.parse(asOf) && b.end > Date.parse(asOf), 'is-click': clickable(b) }"
        :style="{ '--c': META[stateOf(b)].color }"
        :aria-label="`${b.label} ${META[stateOf(b)].label}`" :disabled="!clickable(b)"
        @mouseenter="enter(i, $event)" @mouseleave="hover = null" @focus="enter(i, $event)" @blur="hover = null" @click="open(b)"
      />
    </div>
    <div class="ht__x faint mono"><span :title="blocks[0] ? formatDate(blocks[0].start) : undefined">{{ blocks[0] ? fmtClock(blocks[0].start) : '—' }}</span><span :title="blocks[48] ? formatDate(blocks[48].start) : undefined">{{ blocks[48] ? fmtClock(blocks[48].start) : '—' }}</span><span :title="asOf ? formatDate(asOf) : undefined">{{ asOf ? fmtClock(Date.parse(asOf)) : '—' }}</span></div>

    <Teleport to="body">
      <div
        v-if="cur" class="ht__card" role="tooltip"
        :style="{ top: `${pos.top}px`, left: `${pos.left}px`, width: `${CARD_W}px`, transform: pos.below ? 'none' : 'translateY(-100%)' }"
      >
        <header class="ht__head">
          <i :style="{ background: META[stateOf(cur)].color }" />
          <b class="mono">{{ cur.label }}</b>
          <span class="ht__tag" :style="{ color: META[stateOf(cur)].text, background: `color-mix(in srgb, ${META[stateOf(cur)].color} 16%, var(--surface))` }">{{ META[stateOf(cur)].label }}</span>
          <span class="ht__span faint">{{ HEALTH_BUCKET_MIN }} {{ t('console.settings.minutes') }}</span>
        </header>
        <div class="ht__main">
          <div>
            <span class="faint">{{ t('console.dashboard.ve0f17253c0') }}</span>
            <b class="mono ht__big" :style="{ color: META[stateOf(cur)].text }">{{ empty || cur.availability == null ? '—' : fmtPercent(cur.availability, 1) }}</b>
          </div>
          <div class="ht__n">
            <span class="faint">{{ t('console.dashboard.v808f38cc4b') }}</span>
            <b class="mono">{{ empty ? '—' : cur.samples }}</b>
          </div>
        </div>
        <div class="ht__ratio">
          <i class="is-ok" :style="{ flex: empty ? 0 : cur.success }" />
          <i class="is-bad" :style="{ flex: empty ? 0 : cur.serviceFailed }" />
        </div>
        <div class="ht__grid">
          <div><i style="background: var(--ok-solid)" />{{ t('console.dashboard.trendFields.successRequests') }}<b class="mono">{{ empty ? '—' : cur.success }}</b></div>
          <div><i style="background: var(--danger-solid)" />{{ t('console.portal.healthCounts.failedRequests') }}<b class="mono">{{ empty ? '—' : cur.serviceFailed }}</b></div>
          <div><i style="background: var(--warn-solid)" />{{ t('console.requests.results.cancelled') }}<b class="mono">{{ empty ? '—' : cur.clientCancelled }}</b></div>
          <div><i style="background: var(--info-solid)" />{{ t('console.portal.healthCounts.callerErrorRequests') }}<b class="mono">{{ empty ? '—' : cur.callerError }}</b></div>
        </div>
        <p v-if="clickable(cur)" class="ht__hint faint">{{ t('console.dashboard.vd33c4e7fd8') }}</p>
      </div>
    </Teleport>
  </UCard>
</template>

<style scoped>
.ht__legend { display: flex; gap: var(--space-3); font-size: var(--text-xs); color: var(--text-2); }
.ht__legend i { display: inline-block; width: 8px; height: 8px; border-radius: 2px; margin-right: 5px; }
.ht__rate { font-size: 18px; color: var(--ok); }
.ht__bar { display: grid; grid-template-columns: repeat(96, 1fr); gap: 2px; height: 28px; }
.ht__cell {
  padding: 0; border: 0; border-radius: 3px; background: var(--c); cursor: default;
  transition: transform var(--dur-fast) var(--ease), opacity var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease);
}
.ht__cell.is-click { cursor: pointer; }
.ht__cell:disabled { cursor: default; }
/* 悬停一格时其余格子变淡，被悬停的格子放大上浮并带同色光晕 */
.ht__bar.is-hovering .ht__cell:not(.is-on) { opacity: 0.45; }
.ht__cell.is-on { position: relative; z-index: 1; transform: translateY(-3px) scale(1.35); box-shadow: 0 0 0 2px var(--surface), 0 4px 12px color-mix(in srgb, var(--c) 60%, transparent); }
.ht__cell:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
/* 当前时段仍在累积：呼吸闪烁 */
.ht__cell.is-live { animation: ht-breathe 2s ease-in-out infinite; }
@keyframes ht-breathe { 50% { opacity: 0.55; box-shadow: 0 0 8px color-mix(in srgb, var(--c) 70%, transparent); } }
@media (prefers-reduced-motion: reduce) {
  .ht__cell { transition: none; }
  .ht__cell.is-live { animation: none; }
  .ht__cell.is-on { transform: none; }
}
.ht__x { display: flex; justify-content: space-between; margin-top: 6px; font-size: 11px; }

.ht__card {
  position: fixed; z-index: var(--z-overlay); display: grid; gap: 10px; padding: 12px 14px; pointer-events: none;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); font-size: var(--text-xs);
}
.ht__head { display: flex; align-items: center; gap: 8px; margin: -12px -14px 0; padding: 10px 14px; background: var(--surface-2); border-radius: var(--radius-md) var(--radius-md) 0 0; }
.ht__head > i { width: 8px; height: 8px; border-radius: 50%; }
.ht__head b { font-size: var(--text-sm); }
.ht__tag { padding: 1px 8px; border-radius: var(--radius-pill); font-weight: 600; }
.ht__span { margin-left: auto; }
.ht__main { display: flex; align-items: flex-end; justify-content: space-between; }
.ht__main > div { display: grid; gap: 2px; }
.ht__big { font-size: 24px; font-weight: 650; line-height: 1.2; }
.ht__n { justify-items: end; }
.ht__n b { font-size: var(--text-lg); }
.ht__ratio { display: flex; height: 6px; gap: 2px; border-radius: 3px; overflow: hidden; background: var(--progress-track); }
.ht__ratio .is-ok { background: var(--ok-solid); }
.ht__ratio .is-bad { background: var(--danger-solid); }
.ht__grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.ht__grid > div { display: flex; align-items: center; gap: 6px; padding: 6px 8px; border-radius: var(--radius-sm); background: var(--surface-2); color: var(--text-2); }
.ht__grid i { width: 6px; height: 6px; border-radius: 50%; }
.ht__grid b { margin-left: auto; color: var(--text); font-weight: 600; }
.ht__hint { margin: 0; text-align: right; }
</style>
