<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { ChartSeries } from './types'
import { formatNumber, t } from '@/i18n'
import { fmtCompact } from '@/utils/format'

/**
 * 趋势图（纯 SVG）：面积线与柱状（可堆叠）混合，支持多系列、悬停十字线与提示。
 * 颜色传 CSS 变量名，主题切换无需重绘。
 * 系列可指定 axis: 'right' 使用右侧独立坐标轴（刻度用该系列颜色）。
 * partialLast 表示最后一个时段尚未结束：最后一段画成虚线，避免不完整的数据看起来像突然下跌。
 * fill 为 true 时撑满父级剩余高度（父级需为纵向 flex），height 作为最小高度；
 * 用于并排等高的卡片里，图表下边与相邻卡片对齐，不留空白。
 * 注意：svg 必须绝对定位铺满绘图区。若用 height: 100%，父级高度不确定时 svg 会按 viewBox 宽高比取高，
 * 绘图区随之变高 → 测得高度变大 → H 变大 → 再变高，切换数据时卡片会被越撑越高。
 */
const props = withDefaults(defineProps<{
  series: ChartSeries[]
  labels: string[]
  height?: number
  formatValue?: (v: number) => string
  /** 刻度默认缩写数量；百分比、耗时等由调用方保留单位，不影响悬停明细。 */
  formatAxis?: (v: number) => string
  /** 轴仅用于绘图；提示可从原始十进制文本取值，避免金额被浮点取整。 */
  formatPoint?: (seriesIndex: number, pointIndex: number) => string
  fill?: boolean
  partialLast?: boolean
  ariaLabel?: string
}>(), { height: 220, formatValue: (v: number) => String(Math.round(v)) })

function axisLabel(value: number) {
  if (props.formatAxis) return props.formatAxis(value)
  const magnitude = Math.abs(value)
  return magnitude >= 1000 ? (value < 0 ? '-' : '') + fmtCompact(magnitude) : formatNumber(value)
}

const W = 1000
const measured = ref(0)
const H = computed(() => (props.fill ? Math.max(props.height, measured.value) : props.height))
const niceMax = (vals: number[]) => {
  const m = Math.max(0, ...vals)
  if (m === 0) return 1
  const mag = 10 ** Math.floor(Math.log10(m))
  return Math.ceil(m / mag) * mag
}
const n = computed(() => props.labels.length)
const hasBars = computed(() => props.series.some(s => s.type === 'bar'))
/** 某轴上每个时段的最大高度：堆叠柱按堆叠合计，线与普通柱按单值 */
function axisValues(axis: 'left' | 'right') {
  const ss = props.series.filter(s => (s.axis ?? 'left') === axis)
  const out: number[] = []
  const stacks = new Map<string, number[]>()
  for (const s of ss) {
    if (s.type === 'bar' && s.stack) {
      const acc = stacks.get(s.stack) ?? Array.from({ length: n.value }, () => 0)
      s.values.forEach((v, i) => { if (v !== null) acc[i]! += v })
      stacks.set(s.stack, acc)
    }
    else {
      out.push(...s.values.filter((value): value is number => value !== null))
    }
  }
  for (const acc of stacks.values()) out.push(...acc)
  return out
}
const max = computed(() => niceMax(axisValues('left')))
const rightSeries = computed(() => props.series.filter(s => s.axis === 'right'))
const maxR = computed(() => niceMax(axisValues('right')))
// 缓存净节省可以为负；坐标域包含真实负值，面积闭合到零线，不把负值裁掉。
const min = computed(() => Math.min(0, ...axisValues('left')))
const minR = computed(() => Math.min(0, ...axisValues('right')))
/** 有柱子时每个时段占一个等宽槽位，点落在槽位中心；纯线图首尾贴边 */
const x = (i: number) => (hasBars.value ? ((i + 0.5) * W) / Math.max(1, n.value) : n.value <= 1 ? 0 : (i * W) / (n.value - 1))
const y = (v: number, axis: 'left' | 'right' = 'left') => {
  const low = axis === 'right' ? minR.value : min.value, high = axis === 'right' ? maxR.value : max.value
  return H.value - 4 - ((v - low) / (high - low)) * (H.value - 12)
}

/** 柱子：按 stack 分组并排，同组内自下而上堆叠；最后一个时段未结束时降低不透明度 */
const bars = computed(() => {
  const barSeries = props.series.filter(s => s.type === 'bar')
  const groups = [...new Set(barSeries.map(s => s.stack ?? s.name))]
  const slot = W / Math.max(1, n.value)
  const bw = (slot * 0.62) / groups.length
  const base = new Map<string, number[]>()
  return barSeries.flatMap((s) => {
    const g = s.stack ?? s.name
    const gi = groups.indexOf(g)
    const acc = base.get(g) ?? Array.from({ length: n.value }, () => 0)
    base.set(g, acc)
    return s.values.flatMap((v, i) => {
      if (v === null) return []
      const axis = s.axis ?? 'left'
      const y0 = y(acc[i]!, axis)
      const y1 = y(acc[i]! + v, axis)
      acc[i]! += v
      return [{ key: `${s.name}-${i}`, color: s.color, x: i * slot + slot * 0.19 + gi * bw, w: bw, y: Math.min(y0, y1), h: Math.abs(y0 - y1), partial: props.partialLast && i === n.value - 1 }]
    })
  })
})
const shapes = computed(() => props.series.filter(s => s.type !== 'bar').flatMap((s) => {
  const segments: string[][] = []
  let current: string[] = []
  s.values.forEach((value, index) => {
    if (value === null) { current = []; return }
    if (!current.length) segments.push(current)
    current.push(`${x(index).toFixed(1)},${y(value, s.axis).toFixed(1)}`)
  })
  return segments.map((coords, index) => {
    const partial = props.partialLast && index === segments.length - 1 && s.values.at(-1) !== null && coords.length > 2
    const solid = partial ? coords.slice(0, -1) : coords
    const first = coords[0]!.split(',')[0], last = coords.at(-1)!.split(',')[0]
    return { ...s, key: `${s.name}-${index}`, line: solid.join(' '), tail: partial ? coords.slice(-2).join(' ') : null, area: `${first},${y(0, s.axis)} ${coords.join(' ')} ${last},${y(0, s.axis)}` }
  })
}))
const ticks = computed(() => [0, 0.25, 0.5, 0.75, 1].map(t => ({ v: min.value + (max.value - min.value) * t, r: minR.value + (maxR.value - minR.value) * t, top: y(min.value + (max.value - min.value) * t) })))

const hover = ref<number | null>(null)
// 周期变化后，旧索引不再对应当前鼠标位置，也可能超出新序列范围。
watch(n, () => { hover.value = null })
const box = ref<HTMLElement | null>(null)
function onMove(e: MouseEvent) {
  const r = box.value?.getBoundingClientRect()
  if (!r || n.value < 1)
    return
  const f = (e.clientX - r.left) / r.width
  hover.value = Math.max(0, Math.min(n.value - 1, hasBars.value ? Math.floor(f * n.value) : Math.round(f * (n.value - 1))))
}
let ro: ResizeObserver | undefined
onMounted(() => {
  if (!props.fill || !box.value)
    return
  ro = new ResizeObserver(([e]) => { measured.value = Math.floor(e!.contentRect.height) })
  ro.observe(box.value)
})
onBeforeUnmount(() => ro?.disconnect())
const hoverPct = computed(() => (hover.value == null ? 0 : (x(hover.value) / W) * 100))
</script>

<template>
  <div class="u-area" :class="{ 'is-fill': fill, 'has-right': rightSeries.length }">
    <div class="u-area__axis" aria-hidden="true">
      <span v-for="t in ticks" :key="t.v" class="num" :style="{ top: `${(t.top / H) * 100}%` }">{{ axisLabel(t.v) }}</span>
    </div>
    <div v-if="rightSeries.length" class="u-area__axis is-right" aria-hidden="true" :style="{ color: rightSeries[0]!.color }">
      <span v-for="t in ticks" :key="`r${t.r}`" class="num" :style="{ top: `${(t.top / H) * 100}%` }">{{ axisLabel(t.r) }}</span>
    </div>
    <div ref="box" class="u-area__plot" :style="fill ? { minHeight: `${height}px` } : { height: `${H}px` }" @mousemove="onMove" @mouseleave="hover = null">
      <svg :viewBox="`0 0 ${W} ${H}`" preserveAspectRatio="none" role="img" :aria-label="ariaLabel ?? t('console.portal.trend')">
        <line v-for="t in ticks" :key="t.v" x1="0" :x2="W" :y1="t.top" :y2="t.top" class="u-area__grid" vector-effect="non-scaling-stroke" />
        <rect v-for="b in bars" :key="b.key" :x="b.x" :y="b.y" :width="b.w" :height="b.h" rx="2" :style="{ fill: b.color }" :opacity="b.partial ? 0.45 : 0.9" />
        <g v-for="s in shapes" :key="s.key">
          <polygon v-if="s.fill !== false && !s.dashed" :points="s.area" :style="{ fill: s.color }" opacity="0.1" />
          <polyline :points="s.line" fill="none" :style="{ stroke: s.color }" :stroke-dasharray="s.dashed ? '5 4' : undefined" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
          <polyline v-if="s.tail" :points="s.tail" fill="none" :style="{ stroke: s.color }" stroke-width="2" stroke-dasharray="4 4" stroke-linecap="round" vector-effect="non-scaling-stroke" opacity="0.7" />
        </g>
      </svg>
      <template v-if="hover != null">
        <div class="u-area__cursor" :style="{ left: `${hoverPct}%` }" />
        <div class="u-area__tip" :class="{ 'is-right': hoverPct > 60 }" :style="{ left: `${hoverPct}%` }">
          <div class="u-area__tip-label">{{ labels[hover] }}</div>
          <!-- 缺失指标保留占位行，避免悬浮框高度随时间点变化。 -->
          <div v-for="(s, index) in series" :key="s.name" class="u-area__tip-row">
            <i :style="{ background: s.color }" />{{ s.name }}
            <b class="num">{{ formatPoint ? formatPoint(index, hover) : s.values[hover] == null ? '—' : formatValue(s.values[hover]!) }}</b>
          </div>
        </div>
      </template>
    </div>
    <div class="u-area__x" aria-hidden="true">
      <span v-for="(l, i) in labels" v-show="i % Math.ceil(labels.length / 6) === 0" :key="i" class="num" :class="{ 'is-last': i === labels.length - 1 }" :style="{ left: `${(x(i) / W) * 100}%` }">{{ l }}</span>
    </div>
  </div>
</template>

<style scoped>
.u-area { position: relative; padding-left: 42px; padding-bottom: 22px; }
.u-area__axis { position: absolute; left: 0; top: 0; bottom: 22px; width: 38px; }
.u-area.has-right { padding-right: 46px; }
.u-area.has-right .u-area__x { right: 46px; }
.u-area__axis.is-right { left: auto; right: 0; width: 42px; }
.u-area__axis.is-right span { right: auto; left: 6px; color: inherit; }
.u-area__axis span { position: absolute; right: 4px; transform: translateY(-50%); font-size: 11px; color: var(--text-3); }
.u-area__plot { position: relative; }
.u-area.is-fill { flex: 1; display: flex; flex-direction: column; min-height: 0; }
.u-area.is-fill .u-area__plot { flex: 1; }
svg { position: absolute; inset: 0; display: block; width: 100%; height: 100%; }
.u-area__grid { stroke: var(--line); stroke-dasharray: 3 4; stroke-width: 1; }
.u-area__cursor { position: absolute; top: 0; bottom: 0; width: 1px; background: var(--line-strong); pointer-events: none; }
.u-area__tip {
  position: absolute; top: 8px; transform: translateX(10px); min-width: 150px; padding: 8px 10px; pointer-events: none;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); font-size: var(--text-xs);
}
.u-area__tip.is-right { transform: translateX(calc(-100% - 10px)); }
.u-area__tip-label { color: var(--text-3); margin-bottom: 4px; }
.u-area__tip-row { display: flex; align-items: center; gap: 6px; color: var(--text-2); }
.u-area__tip-row i { width: 8px; height: 8px; border-radius: 2px; }
.u-area__tip-row b { margin-left: auto; padding-left: 12px; color: var(--text); }
.u-area__x { position: absolute; left: 42px; right: 0; bottom: 0; height: 18px; }
.u-area__x span { position: absolute; transform: translateX(-50%); font-size: 11px; color: var(--text-3); white-space: nowrap; }
.u-area__x span:first-child { transform: none; }
/* 落在最右端的刻度向左对齐到端点，居中会越出绘图区 */
.u-area__x span.is-last { transform: translateX(-100%); }
</style>
