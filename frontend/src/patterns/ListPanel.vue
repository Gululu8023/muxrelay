<script setup lang="ts">
/**
 * 列表面板：全站所有列表共用的外框，结构固定为：
 *   工具栏 / 批量条（选中后出现）/ 表格 / 分页
 *  - 工具栏始终可见，批量条是在它下方追加的一条，不替换、不遮挡搜索与筛选
 *  - 表格占满剩余高度并在内部滚动，表头吸顶
 *  - 分页固定在底部，不随表格滚动
 * fill 时占满父容器剩余高度（配合 .page-fill）；否则使用 height 指定的固定高度。
 * title：同一页还有其他卡片或多个分区时必须给标题（和条数）；列表独占整页的页面可省略。
 */
withDefaults(defineProps<{ fill?: boolean, height?: string, title?: string, count?: number | string, description?: string }>(), { fill: true })
</script>

<template>
  <section class="lp" :class="{ 'is-fill': fill }" :style="!fill && height ? { height } : undefined">
    <header v-if="title" class="lp__head">
      <h3>{{ title }}</h3>
      <span v-if="count != null" class="lp__count mono">{{ count }}</span>
      <p v-if="description">{{ description }}</p>
      <div v-if="$slots.actions" class="lp__actions"><slot name="actions" /></div>
    </header>
    <div v-if="$slots.toolbar" class="lp__toolbar"><slot name="toolbar" /></div>
    <div v-if="$slots.bulk" class="lp__bulk"><slot name="bulk" /></div>
    <div class="lp__body"><slot /></div>
    <footer v-if="$slots.footer" class="lp__foot"><slot name="footer" /></footer>
  </section>
</template>

<style scoped>
.lp {
  display: flex; flex-direction: column; min-height: 0; min-width: 0; overflow: hidden;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-1);
}
/* 随内容增长，以父容器可用高度为上限：行少时不留空白，行多时表格内部滚动 */
.lp.is-fill { flex: 0 1 auto; }
/* 标题、工具栏、表格首尾列、分页统一 20px 左右边距（--space-5），形成一条左右边线 */
.lp__head { flex: none; display: flex; align-items: center; gap: var(--space-2); padding: var(--space-3) var(--space-5) 0; }
.lp__head:has(+ .lp__body) { padding-bottom: var(--space-3); border-bottom: 1px solid var(--line); }
.lp__head h3 { font-size: var(--fs-title); font-weight: var(--fw-title); }
.lp__count { font-size: var(--text-xs); color: var(--text-3); padding: 1px 8px; background: var(--surface-2); border-radius: var(--radius-pill); }
.lp__head p { font-size: var(--fs-desc); color: var(--text-2); margin-left: var(--space-2); }
.lp__actions { margin-left: auto; display: flex; gap: var(--space-2); }
.lp__toolbar { flex: none; padding: var(--space-3) var(--space-5); border-bottom: 1px solid var(--line); }
.lp__bulk { flex: none; border-bottom: 1px solid var(--line); }
.lp__body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.lp__body > :deep(.u-table) { flex: 1; min-height: 0; }
.lp__foot { flex: none; border-top: 1px solid var(--line); }
</style>
