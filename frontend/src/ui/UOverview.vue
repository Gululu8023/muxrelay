<script setup lang="ts">
import { t } from '@/i18n'
import UIconTile from './UIconTile.vue'
import type { Tone } from './types'

/**
 * 预览卡条：列表页顶部的健康概览。
 * 传入 selected（可为 null）时卡片可点击，作为下方列表的快捷筛选：选中项高亮，再点一次取消（emit null）。
 * 结构与系统概览的指标卡（StatTile）一致：图标方块 + 标签 → 大数字 → 底部灰底说明条；tone 同时决定图标与数字的颜色。
 */
const props = defineProps<{
  items: { key?: string, label: string, value: number | string, hint?: string, tone?: Tone, icon?: object }[]
  selected?: string | null
}>()
const emit = defineEmits<{ select: [key: string | null] }>()
const selectable = () => props.selected !== undefined
function pick(key?: string) {
  if (selectable() && key)
    emit('select', props.selected === key ? null : key)
}
</script>

<template>
  <div class="u-ov" role="group" :aria-label="t('console.nav.dashboard')">
    <component
      :is="selectable() && it.key ? 'button' : 'div'" v-for="it in items" :key="it.label" class="u-ov__item"
      :class="[it.tone ? `is-${it.tone}` : '', { 'is-selectable': selectable() && it.key, 'is-selected': selectable() && it.key === selected }]"
      :type="selectable() && it.key ? 'button' : undefined" :aria-pressed="selectable() && it.key ? it.key === selected : undefined"
      @click="pick(it.key)"
    >
      <div class="u-ov__head">
        <UIconTile v-if="it.icon" :icon="it.icon" :tone="it.tone ?? 'neutral'" />
        <span class="u-ov__label">{{ it.label }}</span>
      </div>
      <b class="u-ov__value mono">{{ it.value }}</b>
      <!-- hint 插槽可在说明条内追加内容（如可点击的补充统计），缺省只显示 hint 文本 -->
      <span class="u-ov__hint"><slot name="hint" :item="it">{{ it.hint ?? '' }}</slot></span>
    </component>
  </div>
</template>

<style scoped>
.u-ov { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: var(--space-3); flex: none; align-items: stretch; }
.u-ov__item { display: flex; flex-direction: column; gap: 8px; padding: var(--space-4); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-1); font: inherit; color: inherit; text-align: left; }
.u-ov__item.is-selectable { cursor: pointer; transition: border-color var(--dur-fast) var(--ease), transform var(--dur-fast) var(--ease); }
.u-ov__item.is-selectable:hover { transform: translateY(-1px); border-color: var(--line-strong); }
.u-ov__item.is-selected { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent), var(--shadow-1); }
.u-ov__head { display: flex; align-items: center; gap: 8px; }
.u-ov__label { font-size: var(--text-sm); color: var(--text-2); }
.u-ov__value { font-size: var(--text-num); font-weight: 650; letter-spacing: -0.02em; line-height: 1.2; }
/* 与指标卡（StatTile）同一结构：图标标签 → 大数字 → 底部灰底说明条；没有说明也占位，同排卡片高度一致 */
.u-ov__hint { margin-top: auto; min-height: 28px; display: flex; align-items: center; padding: 0 10px; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); color: var(--text-2); }
.is-ok .u-ov__value { color: var(--ok); }
.is-warn .u-ov__value { color: var(--warn); }
.is-danger .u-ov__value { color: var(--danger); }
</style>
