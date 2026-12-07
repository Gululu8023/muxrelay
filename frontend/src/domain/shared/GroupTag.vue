<script setup lang="ts">
import { computed } from 'vue'
import { tintOfHex } from './tint'

/**
 * 分组标签：默认用分组自带颜色（淡底色 + 同色文字，用于分组管理页与弹窗）；
 * plain 时灰底灰字、忽略 color（用于各列表的分组列，避免一行多种色相）。
 */
const props = defineProps<{ name: string, color?: string, plain?: boolean }>()
const tint = computed(() => (props.color ? tintOfHex(props.color) : null))
</script>

<template>
  <span class="gt" :class="[{ 'is-plain': plain || !tint }, tint ? `tint-${tint}` : '']">{{ name }}</span>
</template>

<style scoped>
.gt {
  display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--radius-pill);
  /* 分组色归到最近的预设色相，颜色值走业务 UI 库色阶 */
  background: var(--tint-bg); color: var(--tint-fg);
  font-size: var(--text-xs); font-weight: 600; white-space: nowrap;
}
.gt.is-plain { background: var(--surface-2); color: var(--text-2); }
</style>
