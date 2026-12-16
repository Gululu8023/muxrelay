<script setup lang="ts">
import { formatNumber, t } from '@/i18n'
import { LayoutGrid } from '@lucide/vue'
import { computed } from 'vue'
import { UPopover, UProgress } from '@/ui'
import { fmtCompact, fmtPercent } from '@/utils/format'

/**
 * 账号列表「用量与额度」合并单元格（参考业务 UI 的用量列）：
 *  第一行：左 Token 总量 + 「Token」小字，右为占比最高的窗口名与占比（如「5小时额度 84%」），
 *    让任一窗口临近耗尽都能直接看到；数字与进度条同用 70%/90% 橙/红阈值；全部未知时为「使用率 —」
 *  第二行：至多两根并排细进度条（未知用虚线；只有一个窗口时占满整行）+ 右侧并发 ⊞ used/max
 * 悬停整个单元格显示窗口名、占比、重置时间与并发。总高度控制在 56px 内。
 * billing='metered' 为按量计费账号：没有额度窗口，显示「按量计费」和一根浅色斜纹长条，Token 为累计用量。
 * 斜纹条只是计费方式的标识，不表示占比，因此不用 UProgress、不暴露为 progressbar。
 * tokenLabel 说明 Token 的统计口径（如「每周窗口内 Token」），显示在悬停里。
 */
const props = withDefaults(defineProps<{
  tokens: number | null
  windows?: { label: string, usedPercent: number | null, resetText?: string }[]
  /** used=null 表示实时租约未知；max=null 是服务端明确的不限额。 */
  concurrency?: { used: number | null, max: number | null }
  billing?: 'quota' | 'metered'
  tokenLabel?: string
}>(), { windows: () => [], billing: 'quota' })

const wins = computed(() => props.windows.slice(0, 2))
// 取占比最高的已知窗口；并列时保留靠前（短周期）的窗口
const peak = computed(() => wins.value.reduce<(typeof wins.value)[number] | null>((top, w) =>
  w.usedPercent != null && (top?.usedPercent == null || w.usedPercent > top.usedPercent) ? w : top, null))
// 与进度条 auto 着色同一阈值：≥70% 橙、≥90% 红
const toneOf = (value: number | null | undefined) => value == null ? '' : value >= 90 ? 'is-danger' : value >= 70 ? 'is-warn' : ''
const peakTone = computed(() => toneOf(peak.value?.usedPercent))
</script>

<template>
  <div class="qc-wrap"><UPopover>
    <template #trigger>
      <div class="qc">
        <div class="qc__top">
          <span class="qc__tok"><b class="mono">{{ tokens == null ? '—' : fmtCompact(tokens) }}</b><small>Token</small></span>
          <span v-if="billing === 'quota'" class="qc__use">{{ peak ? peak.label : t('console.quotaCell.used') }} <b class="mono" :class="peakTone">{{ peak?.usedPercent == null ? '—' : fmtPercent(peak.usedPercent, 0) }}</b></span>
          <span v-else class="qc__use">{{ t('console.quotaCell.metered') }}</span>
        </div>
        <div class="qc__bot">
          <div v-if="billing === 'quota'" class="qc__bars"><UProgress v-for="(w, i) in wins" :key="i" :value="w.usedPercent" auto /></div>
          <div v-else class="qc__bars"><i class="qc__metered" aria-hidden="true" /></div>
          <span v-if="concurrency" class="qc__cc mono"><LayoutGrid :size="11" />{{ concurrency.used ?? '—' }}/{{ concurrency.max ?? '∞' }}</span>
        </div>
      </div>
    </template>
    <!-- 分两组（与延迟明细同一写法）：用量 = 当前 Token 与并发；额度窗口 = 每个窗口两行（名称 + 占比 / 重置时间），不再挤在一行 -->
    <div class="qc__pop">
      <section class="qc__group">
        <h5>{{ t('console.quotaCell.usageGroup') }}</h5>
        <div class="qc__row"><span>{{ tokenLabel ?? t('console.quotaCell.windowTokens') }}</span><b class="mono">{{ tokens == null ? '—' : formatNumber(tokens) }}</b></div>
        <div v-if="concurrency" class="qc__row"><span>{{ t('console.key.liveConcurrency') }}</span><b class="mono">{{ concurrency.used ?? '—' }} / {{ concurrency.max ?? '∞' }}</b></div>
      </section>
      <section class="qc__group">
        <h5>{{ t('console.quotaCell.windowsGroup') }}</h5>
        <template v-if="billing === 'quota'">
          <div v-for="(w, i) in wins" :key="i" class="qc__win">
            <div class="qc__row"><span>{{ w.label }}</span><b class="mono" :class="toneOf(w.usedPercent)">{{ w.usedPercent == null ? '—' : fmtPercent(w.usedPercent, 0) }}</b></div>
            <small v-if="w.resetText">{{ t('console.quotaCell.resetAt', { at: w.resetText }) }}</small>
          </div>
        </template>
        <div v-else class="qc__row"><span>{{ t('console.quotaCell.billing') }}</span><b>{{ t('console.quotaCell.noWindow') }}</b></div>
      </section>
    </div>
  </UPopover></div>
</template>

<style scoped>
.qc-wrap { width: 100%; }
.qc-wrap :deep(.u-pop-trigger) { display: flex; width: 100%; }
.qc { display: grid; gap: 5px; width: 100%; max-height: 56px; min-width: 0; line-height: 1.2; }
.qc__top, .qc__bot { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.qc__tok { display: inline-flex; align-items: baseline; gap: 4px; }
.qc__tok b { font-size: var(--text-md); }
.qc__tok small, .qc__use { font-size: var(--text-xs); color: var(--text-3); }
.qc__use b { color: var(--text-2); font-weight: 600; }
.qc__use b.is-warn { color: var(--warn); }
.qc__use b.is-danger { color: var(--danger); }
/* 按量计费标识条：信息色斜纹，与额度条的青/橙/红区分，避免被读成已满的 100% */
.qc__metered { display: block; height: 4px; border-radius: var(--radius-pill);
  background: repeating-linear-gradient(135deg, color-mix(in srgb, var(--info-solid) 45%, var(--progress-track)) 0 4px, color-mix(in srgb, var(--info-solid) 18%, var(--progress-track)) 4px 8px); }
.qc__bars { flex: 1; display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 4px; min-width: 0; }
.qc__bars :deep(.u-prog) { height: 4px; }
.qc__cc { display: inline-flex; align-items: center; gap: 3px; font-size: var(--text-xs); color: var(--text-3); flex: none; }
.qc__pop { display: grid; gap: 12px; min-width: 220px; }
/* 分组标题与延迟明细（RequestLatencyDetails）一致 */
.qc__group { display: grid; gap: 6px; }
.qc__group h5 { margin: 0; font-size: var(--text-xs); font-weight: 600; color: var(--text-3); }
.qc__row { display: flex; justify-content: space-between; gap: var(--space-4); }
.qc__row > span:first-child { color: var(--text-2); }
.qc__row b.is-warn { color: var(--warn); }
.qc__row b.is-danger { color: var(--danger); }
.qc__win { display: grid; gap: 1px; }
.qc__win small { font-size: var(--text-xs); color: var(--text-3); }
</style>
