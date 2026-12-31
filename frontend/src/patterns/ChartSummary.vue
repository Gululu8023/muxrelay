<script setup lang="ts">
import { t } from '@/i18n'
import { CircleHelp } from '@lucide/vue'
import { UPopover } from '@/ui'
/**
 * 图表卡顶部的单行统计条，兼作图例：每项「色点 + 标签 + 数值」，色点与下方图表系列一一对应。
 * 系统概览的使用趋势、请求分析的健康趋势与延迟卡共用，保证同类卡片高度与样式一致（约 36px，不把图表挤矮）。
 * 可点击的项（clickable）用于筛选，active 表示已选中；value 为 null 显示「—」（未知不写成 0）。
 */
export interface SummaryItem { key: string, label: string, value: string | null, hint?: string, color?: string | null, tone?: 'danger' | 'warn', clickable?: boolean, active?: boolean }
defineProps<{ items: SummaryItem[] }>()
const emit = defineEmits<{ pick: [key: string] }>()
</script>

<template>
  <div class="cs" :style="{ gridTemplateColumns: `repeat(${items.length}, minmax(0, 1fr))` }">
    <component
      :is="it.clickable ? 'button' : 'div'" v-for="it in items" :key="it.key" class="cs__item"
      :class="{ 'is-click': it.clickable, 'is-active': it.active }" :type="it.clickable ? 'button' : undefined"
      :title="it.clickable ? t('console.requests.filterRecords') : undefined" @click="it.clickable && emit('pick', it.key)"
    >
      <span><i v-if="it.color" :style="{ background: it.color }" />{{ it.label }}<UPopover v-if="it.hint"><template #trigger><button type="button" class="cs__help" :aria-label="it.label"><CircleHelp :size="13" /></button></template>{{ it.hint }}</UPopover></span>
      <b class="mono" :class="it.tone && `is-${it.tone}`">{{ it.value ?? '—' }}</b>
    </component>
  </div>
</template>

<style scoped>
.cs { display: grid; gap: var(--space-3); padding: 0 var(--space-3); margin-bottom: var(--space-2); background: var(--surface-2); border-radius: var(--radius-md); }
.cs__item { display: flex; align-items: center; gap: 8px; min-height: 36px; min-width: 0; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; }
.cs__item.is-click { cursor: pointer; }
.cs__item.is-click:hover span, .cs__item.is-active span { color: var(--text); }
.cs__item.is-active b { text-decoration: underline; text-underline-offset: 4px; }
.cs__item span { display: inline-flex; align-items: center; gap: 6px; font-size: var(--text-xs); color: var(--text-2); white-space: nowrap; }
.cs__help { display: inline-flex; border: 0; padding: 0; background: none; color: var(--text-3); cursor: pointer; }
.cs__help:hover { color: var(--text-2); }
.cs__item i { width: 8px; height: 8px; border-radius: 3px; }
.cs__item b { font-size: 15px; font-weight: 650; }
.cs__item b.is-danger { color: var(--danger); }
.cs__item b.is-warn { color: var(--warn); }
</style>
