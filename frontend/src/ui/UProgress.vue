<script setup lang="ts">
import { computed } from 'vue'

/**
 * value 为 null 表示未知，显示虚线占位，不画成 0%。auto 时按占用比例自动变色。
 * unlimited 表示没有上限（不限额、按量计费），显示信息色斜纹，优先于 value，不能读成已满或未知。
 */
const props = withDefaults(defineProps<{ value?: number | null, tone?: 'accent' | 'ok' | 'warn' | 'danger', auto?: boolean, unlimited?: boolean }>(), { tone: 'accent' })
const resolved = computed(() => {
  if (!props.auto || props.value == null)
    return props.tone
  return props.value >= 90 ? 'danger' : props.value >= 70 ? 'warn' : props.tone
})
</script>

<template>
  <div v-if="unlimited" class="u-prog is-unlimited" aria-hidden="true" />
  <div v-else class="u-prog" :class="[`u-prog--${resolved}`, { 'is-unknown': value == null }]" role="progressbar" :aria-valuenow="value ?? undefined" aria-valuemin="0" aria-valuemax="100">
    <div v-if="value != null" class="u-prog__fill" :style="{ width: `${Math.min(100, Math.max(0, value))}%` }" />
  </div>
</template>

<style scoped>
/* 轨道用半透明的 --progress-track：进度条常放在隔行、悬停行或灰色卡片里，实色轨道会与这些底色几乎同色 */
.u-prog { height: 6px; background: var(--progress-track); border-radius: var(--radius-pill); overflow: hidden; }
.u-prog.is-unknown { background: repeating-linear-gradient(90deg, var(--line-strong) 0 4px, transparent 4px 8px); }
.u-prog.is-unlimited { background: repeating-linear-gradient(135deg, color-mix(in srgb, var(--info-solid) 45%, var(--progress-track)) 0 4px, color-mix(in srgb, var(--info-solid) 18%, var(--progress-track)) 4px 8px); }
.u-prog__fill { height: 100%; border-radius: inherit; transition: width var(--dur) var(--ease); }
.u-prog--accent .u-prog__fill { background: var(--accent); }
.u-prog--ok .u-prog__fill { background: var(--ok-solid); }
.u-prog--warn .u-prog__fill { background: var(--warn-solid); }
.u-prog--danger .u-prog__fill { background: var(--danger-solid); }
</style>
