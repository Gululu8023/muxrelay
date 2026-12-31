<script setup lang="ts">
/**
 * 卡片：全站统一的标题体系。
 *  - 标题（--fs-title）：这张卡片是什么
 *  - 描述（--fs-desc）：一句话说明范围或口径，不写操作教程
 *  - status 插槽：紧跟标题的状态文字，描述整张卡片，不与右侧按钮混排
 *  - actions：右侧操作，只放与卡片整体相关的按钮
 * flush 用于表格或设置行等需要通栏的内容：标题下加分隔线，内容不留内边距。
 */
defineProps<{ title?: string, description?: string, flush?: boolean }>()
</script>

<template>
  <section class="u-card" :class="{ 'is-headed': title || $slots.header }">
    <header v-if="title || $slots.header" class="u-card__head" :class="{ 'has-rule': flush }">
      <slot name="header">
        <div class="u-card__titles">
          <div class="u-card__title"><h3>{{ title }}</h3><slot name="status" /></div>
          <p v-if="description">{{ description }}</p>
        </div>
      </slot>
      <div v-if="$slots.actions" class="u-card__actions"><slot name="actions" /></div>
    </header>
    <div class="u-card__body" :class="{ 'is-flush': flush }"><slot /></div>
  </section>
</template>

<style scoped>
.u-card {
  display: flex; flex-direction: column; min-width: 0; background: var(--surface);
  border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-1);
}
.u-card__head { display: flex; align-items: center; gap: var(--space-3); padding: var(--pad-card); min-height: 56px; }
.u-card__head.has-rule { border-bottom: 1px solid var(--line); }
.u-card__titles { min-width: 0; }
.u-card__title { display: flex; flex-wrap: wrap; align-items: center; gap: 0 var(--space-3); }
h3 { font-size: var(--fs-title); font-weight: var(--fw-title); line-height: 1.35; }
p { margin-top: 4px; font-size: var(--fs-desc); font-weight: 500; color: var(--text-2); }
.u-card__actions { margin-left: auto; display: flex; align-items: center; gap: var(--space-2); }
.u-card__body { --table-edge: var(--pad-card); padding: var(--pad-card); flex: 1; min-height: 0; }
.is-headed > .u-card__body:not(.is-flush) { padding-top: 0; }
.u-card__body.is-flush { padding: 0; }
</style>

<style>
/* 通栏卡片以表格收尾（无分页底栏）时，末行隔行底色会贴住卡片底边，像没有收口；留一段卡片底色。
   用非 scoped 样式：:has() 内的子选择器需要匹配 UTable 的根元素 */
.u-card__body.is-flush:has(> .u-table:last-child) { padding-bottom: var(--space-2); }
</style>
