<script setup lang="ts">
import { t } from '@/i18n'
import { LayoutGrid } from '@lucide/vue'
import { computed } from 'vue'
import { UPopover, UProgress } from '@/ui'
import { fmtCompact, fmtPercent } from '@/utils/format'

/**
 * 账号列表「用量与额度」合并单元格（参考业务 UI 的用量列）：
 *  第一行：左 Token 总量 + 「Token」小字，右「使用率 xx%」（取窗口最大占比，未知为「—」）
 *  第二行：至多两根并排细进度条（70%/90% 变橙/红，未知用虚线）+ 右侧并发 ⊞ used/max
 * 悬停整个单元格显示窗口名、占比、重置时间与并发。总高度控制在 56px 内。
 * billing='metered' 为按量计费账号：没有额度窗口，只显示「按量计费」，Token 为累计用量。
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
const maxUsed = computed(() => {
  const v = wins.value.map(w => w.usedPercent).filter((x): x is number => x != null)
  return v.length ? Math.max(...v) : null
})
</script>

<template>
  <div class="qc-wrap"><UPopover>
    <template #trigger>
      <div class="qc">
        <div class="qc__top">
          <span class="qc__tok"><b class="mono">{{ tokens == null ? '—' : fmtCompact(tokens) }}</b><small>Token</small></span>
          <span v-if="billing === 'quota'" class="qc__use">{{ t('console.quotaCell.used') }} <b class="mono">{{ maxUsed == null ? '—' : fmtPercent(maxUsed, 0) }}</b></span>
          <span v-else class="qc__use">{{ t('console.quotaCell.metered') }}</span>
        </div>
        <div class="qc__bot">
          <div v-if="billing === 'quota'" class="qc__bars"><UProgress v-for="(w, i) in wins" :key="i" :value="w.usedPercent" auto /></div>
          <div v-else class="qc__bars" />
          <span v-if="concurrency" class="qc__cc mono"><LayoutGrid :size="11" />{{ concurrency.used ?? '—' }}/{{ concurrency.max ?? '∞' }}</span>
        </div>
      </div>
    </template>
    <div class="qc__pop">
      <div class="qc__row"><span>{{ tokenLabel ?? t('console.quotaCell.windowTokens') }}</span><b class="mono">{{ tokens == null ? '—' : fmtCompact(tokens) }}</b></div>
      <template v-if="billing === 'quota'">
        <div v-for="(w, i) in wins" :key="i" class="qc__row">
          <span>{{ w.label }}</span>
          <span><b class="mono">{{ w.usedPercent == null ? '—' : fmtPercent(w.usedPercent, 0) }}</b><em v-if="w.resetText">{{ w.resetText }}</em></span>
        </div>
      </template>
      <div v-else class="qc__row"><span>{{ t('console.quotaCell.billing') }}</span><b>{{ t('console.quotaCell.noWindow') }}</b></div>
      <div v-if="concurrency" class="qc__row"><span>{{ t('console.key.liveConcurrency') }}</span><b class="mono">{{ concurrency.used ?? '—' }} / {{ concurrency.max ?? '∞' }}</b></div>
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
.qc__bars { flex: 1; display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 4px; min-width: 0; }
.qc__bars :deep(.u-prog) { height: 4px; }
.qc__cc { display: inline-flex; align-items: center; gap: 3px; font-size: var(--text-xs); color: var(--text-3); flex: none; }
.qc__pop { display: grid; gap: 6px; min-width: 200px; }
.qc__row { display: flex; justify-content: space-between; gap: var(--space-4); }
.qc__row > span:first-child { color: var(--text-3); }
.qc__row em { margin-left: 8px; font-style: normal; color: var(--text-3); font-size: var(--text-xs); }
</style>
