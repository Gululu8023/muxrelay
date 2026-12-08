<script setup lang="ts">
import { computed } from 'vue'
import { tintOfText } from './tint'
import type { Tint } from './tint'

/**
 * 订阅套餐胶囊：按套餐名取固定色相与浓淡档（参考 cprs：浓底表示身份/分类，同色相的低档套餐用淡底区分）。
 * tint 显式指定色相时跳过名称匹配与哈希（用于 API 账号等非套餐标签，可用哈希池之外的 info），strong 指定浓底。
 * 未识别的套餐按名称哈希取色、用淡底。
 */
const props = defineProps<{ plan: string, tint?: Tint | 'info', strong?: boolean }>()
// 按顺序匹配（先长后短：Pro Lite 先于 Pro）；套餐色避开红色，红色在列表里表示错误
const PLANS: [key: string, tint: Tint, strong: boolean][] = [
  ['prolite', 'purple', false], ['pro', 'purple', true],
  ['ultra', 'blue', true], ['max', 'blue', false],
  ['business', 'orange', true], ['team', 'orange', true],
  ['plus', 'cyan', true], ['free', 'green', false],
]
const style = computed(() => {
  if (props.tint) return { tint: props.tint, strong: props.strong }
  const key = props.plan.toLowerCase().replace(/\s+/g, '')
  const hit = PLANS.find(([name]) => key.includes(name))
  return hit ? { tint: hit[1], strong: hit[2] } : { tint: tintOfText(key), strong: false }
})
</script>

<template>
  <span class="pt" :class="[`tint-${style.tint}`, { 'tint-strong': style.strong }]">{{ plan }}</span>
</template>

<style scoped>
.pt { display: inline-flex; align-items: center; height: 22px; padding: 0 10px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 650; white-space: nowrap; background: var(--tint-bg); color: var(--tint-fg); }
</style>
