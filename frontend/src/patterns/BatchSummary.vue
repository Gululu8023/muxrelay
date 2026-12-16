<script setup lang="ts" generic="T extends { id: string, label: string }">
import { t } from '@/i18n'

/**
 * 批量操作弹窗里的“所选对象”摘要：一行写数量与分组计数，明细默认折叠，展开后限高滚动。
 * 选中对象可能多达上百项，不能整串铺开挤占表单；需要核对具体对象时再展开。
 *  - groups：按平台、处置等维度的计数，可用 group 插槽自绘（如平台图标）。
 *  - item 插槽：自绘明细行左侧（图标与名称），默认显示 label；meta 插槽放右侧附加信息（所属分组、状态等）。
 */
defineProps<{ title: string, groups?: { key: string, label: string, count: number }[], items: T[] }>()
</script>

<template>
  <div class="bs">
    <div class="bs__line">
      <b>{{ title }}</b>
      <span v-for="group in groups ?? []" :key="group.key" class="bs__group"><slot name="group" :group="group">{{ group.label }}</slot><span class="mono">{{ group.count }}</span></span>
    </div>
    <details v-if="items.length">
      <summary>{{ t('console.batch.showItems') }}</summary>
      <ul class="bs__items">
        <li v-for="item in items" :key="item.id"><span class="bs__name"><slot name="item" :item="item">{{ item.label }}</slot></span><span v-if="$slots.meta" class="bs__meta"><slot name="meta" :item="item" /></span></li>
      </ul>
    </details>
  </div>
</template>

<style scoped>
.bs { display: grid; gap: var(--space-1); padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); font-size: var(--text-sm); }
.bs__line { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-1) var(--space-3); }
.bs__group { display: inline-flex; align-items: center; gap: 6px; color: var(--text-2); }
.bs summary { width: max-content; color: var(--text-2); font-size: var(--text-xs); cursor: pointer; }
/* 明细为带分隔的行：左侧图标与名称，右侧附加信息；限高滚动 */
.bs__items { max-height: 200px; overflow: auto; margin: var(--space-2) 0 0; padding: 0 var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); list-style: none; }
.bs__items li { display: flex; align-items: center; gap: var(--space-3); min-height: 34px; padding: 6px 0; border-bottom: 1px solid var(--line); }
.bs__items li:last-child { border-bottom: 0; }
.bs__name { display: flex; flex: 1; align-items: center; gap: 8px; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.bs__meta { display: inline-flex; flex: none; align-items: center; gap: 6px; color: var(--text-2); font-size: var(--text-xs); }
</style>
