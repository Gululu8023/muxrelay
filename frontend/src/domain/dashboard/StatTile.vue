<script setup lang="ts">
import { ArrowDown, ArrowUp, Info, Minus } from '@lucide/vue'
import { UIconTile, UValue } from '@/ui'
import type { MetricHue } from '@/domain/shared/metricHue'
import type { Tone } from '@/ui'

/**
 * 指标卡：左上图标方块 + 标签；数字行是大数字、趋势箭头（delta）和右侧迷你趋势线（默认插槽）；
 * 底部可选一条灰底键值条（foot，至多两项），再下面是 lines 说明行（请求分析等不带趋势的场景）。
 * 趋势箭头只表示相对上一周期的方向，颜色表示好坏（缓存命中率下降是红色，错误率下降是绿色），
 * 所以 dir 与 tone 分开传。value 为 null 显示「—」，不当作 0；此时不显示箭头。
 * 概览与请求分析共用，等高排列时由 CardRow 拉伸。
 */
export interface StatDelta { dir: 'up' | 'down' | 'flat', text: string, tone?: 'ok' | 'danger' | 'neutral', hint?: string }
defineProps<{
  label: string
  icon: object
  tone?: Tone
  /** 指标色相（domain/shared/metricHue.ts），同一指标全站同色；给了 hue 就不用 tone */
  hue?: MetricHue
  value?: number | string | null
  format?: (v: number) => string
  /** 数字按 K / M / B 缩写，悬停看精确值（见 UValue） */
  compact?: boolean
  loading?: boolean
  unknownHint?: string
  delta?: StatDelta | null
  /** 底部键值条：字符串原样展示，数字缩写并保留精确值；输入 / 输出分别传原值，未知传 null。 */
  foot?: { label: string, value: string | number | null | [number | null, number | null], tone?: 'ok' | 'warn' | 'danger' | 'info' }[]
  /** 口径补充（如「N 条未计价，仅含已知部分」）：标签旁一个 ⓘ，悬停查看，不占版面 */
  note?: string
  /** 说明行：delta 行可带强调色 */
  lines?: { text: string, tone?: 'ok' | 'warn' | 'danger' }[]
}>()
</script>

<template>
  <div class="st">
    <div class="st__head"><UIconTile :icon="icon" :tone="tone ?? 'accent'" :hue="hue" /><span>{{ label }}</span><span v-if="note" class="st__note" role="img" :title="note" :aria-label="note"><Info :size="13" /></span></div>
    <div class="st__row">
      <div class="st__main">
        <b class="st__v mono"><UValue :value="value" :format="format" :compact="compact" :loading="loading" :unknown-hint="unknownHint" /></b>
        <span v-if="delta && value != null && !loading" class="st__d" :class="`is-${delta.tone ?? 'neutral'}`" :title="delta.hint">
          <ArrowUp v-if="delta.dir === 'up'" :size="14" /><ArrowDown v-else-if="delta.dir === 'down'" :size="14" /><Minus v-else :size="14" />
          <small class="mono">{{ delta.text }}</small>
        </span>
      </div>
      <div v-if="$slots.default" class="st__spark"><slot /></div>
    </div>
    <div v-for="(l, i) in lines" :key="i" class="st__l" :class="l.tone ? `is-${l.tone}` : ''">{{ l.text }}</div>
    <div v-if="foot?.length" class="st__foot">
      <span v-for="f in foot" :key="f.label"><em>{{ f.label }}</em><b class="mono" :class="f.tone ? `is-${f.tone}` : ''">
        <template v-if="Array.isArray(f.value)"><UValue :value="f.value[0] ?? '—'" compact /> / <UValue :value="f.value[1] ?? '—'" compact /></template>
        <UValue v-else :value="f.value ?? '—'" compact />
      </b></span>
    </div>
  </div>
</template>

<style scoped>
.st__note { display: inline-flex; color: var(--warn); cursor: pointer; }
.st { display: flex; flex-direction: column; gap: 2px; min-width: 0; padding: var(--pad-card); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-1); }
.st__head { display: flex; align-items: center; gap: 10px; color: var(--text-2); font-size: var(--text-sm); margin-bottom: 6px; }
.st__row { margin-bottom: 8px; display: flex; align-items: flex-end; justify-content: space-between; gap: var(--space-3); }
.st__main { display: flex; align-items: baseline; gap: 6px; min-width: 0; }
.st__v { font-size: var(--text-num); font-weight: 650; letter-spacing: -0.02em; line-height: 1.15; }
.st__d { display: inline-flex; align-items: center; gap: 2px; font-weight: 650; white-space: nowrap; }
.st__d small { font-size: var(--text-xs); }
.st__d.is-ok { color: var(--ok); }
.st__d.is-danger { color: var(--danger); }
.st__d.is-neutral { color: var(--text-3); }
.st__spark { flex: 0 0 42%; max-width: 180px; align-self: flex-end; }
.st__l { font-size: var(--text-xs); color: var(--text-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.st__l.is-ok { color: var(--ok); font-weight: 600; }
.st__l.is-warn { color: var(--warn); }
.st__l.is-danger { color: var(--danger); }
.st__foot { display: flex; justify-content: space-between; gap: var(--space-3); margin-top: auto; padding: 6px 10px; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.st__foot > span { display: inline-flex; gap: 8px; align-items: baseline; min-width: 0; }
.st__foot em { font-style: normal; color: var(--text-3); white-space: nowrap; }
.st__foot b { font-weight: 600; color: var(--text-2); }
.st__foot b.is-ok { color: var(--ok); }
.st__foot b.is-warn { color: var(--warn); }
.st__foot b.is-danger { color: var(--danger); }
.st__foot b.is-info { color: var(--info); }
</style>
