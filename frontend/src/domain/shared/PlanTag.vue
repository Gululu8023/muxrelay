<script setup lang="ts">
import { computed } from 'vue'
import { tintOfText } from './tint'
import type { Tint } from './tint'

/** 订阅套餐胶囊：按套餐名取固定色相，淡底色 + 同色文字。 */
const props = defineProps<{ plan: string }>()
// 套餐色避开红色：红色在列表里表示错误
const TINT_OF: Record<string, Tint> = { plus: 'cyan', pro: 'purple', team: 'orange', max: 'blue', ultra: 'blue', free: 'green' }
const tint = computed(() => {
  const k = props.plan.toLowerCase()
  const hit = Object.keys(TINT_OF).find(n => k.includes(n))
  return hit ? TINT_OF[hit]! : tintOfText(k)
})
</script>

<template>
  <span class="pt" :class="`tint-${tint}`">{{ plan }}</span>
</template>

<style scoped>
.pt { display: inline-flex; align-items: center; height: 22px; padding: 0 10px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 650; white-space: nowrap; background: var(--tint-bg); color: var(--tint-fg); }
</style>
