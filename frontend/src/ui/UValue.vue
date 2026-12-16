<script setup lang="ts">
import { computed } from 'vue'
import USkeleton from './USkeleton.vue'
import { formatNumber, t } from '@/i18n'
import { fmtCompact } from '@/utils/format'

/**
 * 四态数值：加载中 / 未知 / 0 / 有值。
 * null 或 undefined 表示"未采集或未知"，显示 —，与真实的 0 严格区分。
 * compact：数字按 K / M / B 缩写显示，被缩写时悬停给出带千分位的精确值（unit 同时附在两者后面）；用于浏览场景，核对场景不用。
 */
const props = defineProps<{
  value?: number | string | null
  loading?: boolean
  format?: (v: number) => string
  compact?: boolean
  unit?: string
  unknownHint?: string
}>()

const suffix = computed(() => props.unit ? ' ' + props.unit : '')
const text = computed(() => {
  if (props.value == null)
    return null
  if (typeof props.value !== 'number')
    return String(props.value)
  return (props.compact ? fmtCompact(props.value) : props.format ? props.format(props.value) : String(props.value)) + suffix.value
})
const exact = computed(() => props.compact && typeof props.value === 'number' && Math.abs(props.value) >= 1000 ? formatNumber(props.value) + suffix.value : undefined)
</script>

<template>
  <!-- 数值与未知态共用节点，悬停期间 hoverTip 才能跟随 title 更新。 -->
  <USkeleton v-if="loading" width="3.2em" />
  <span v-else :class="text == null ? 'u-unknown' : 'num'" :title="text == null ? (unknownHint ?? t('console.unknown')) : exact">{{ text ?? '—' }}</span>
</template>

<style scoped>
.u-unknown { color: var(--text-3); cursor: pointer; }
</style>
