<script setup lang="ts">
import { computed } from 'vue'
import { tintOfText } from './tint'

/** 名称首字彩色方块：按名称哈希取稳定色相，淡底色 + 同色字，约 34px，不撑高行。 */
const props = defineProps<{ name: string, size?: number }>()
// 业务 UI 库的预设色相，按名称稳定哈希取色
const tint = computed(() => tintOfText(props.name, ['blue', 'cyan', 'green', 'orange', 'purple']))
</script>

<template>
  <span class="na" :class="`tint-${tint}`" :style="{ 'width': `${size ?? 34}px`, 'height': `${size ?? 34}px` }" aria-hidden="true">{{ name.charAt(0).toUpperCase() }}</span>
</template>

<style scoped>
.na {
  display: inline-grid; place-items: center; flex: none; border-radius: var(--radius-md); font-weight: 700; font-size: var(--text-md);
  background: var(--tint-bg); color: var(--tint-fg);
}
</style>
