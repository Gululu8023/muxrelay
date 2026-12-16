<script setup lang="ts">
/**
 * 展开区的一栏：白底细边小面板（无阴影），小标题（13px）+ 可选说明 + 右侧操作。
 * 正文最大高度取 300px 与视口 40% 的较小者，超出时栏内滚动，避免某一栏把整行展开区撑高。
 * fixed 时正文固定为该高度：用于内容随异步数据增减的栏，避免加载骨架与实际数据切换时整行展开区伸缩；同一展开区的各栏应一致传入。
 * 栏内表格贴齐面板内边距（--table-edge: 0），表头底色与面板一致。
 */
defineProps<{ title: string, description?: string, fixed?: boolean }>()
</script>

<template>
  <section class="xs" :class="{ 'is-fixed': fixed }">
    <header class="xs__head">
      <h4>{{ title }}</h4>
      <span v-if="description || $slots.description" class="xs__desc"><slot name="description">{{ description }}</slot></span>
      <span v-if="$slots.actions" class="xs__actions"><slot name="actions" /></span>
    </header>
    <div class="xs__body"><slot /></div>
  </section>
</template>

<style scoped>
.xs { display: flex; flex-direction: column; gap: var(--space-3); min-width: 0; padding: var(--space-3) var(--space-4) var(--space-4); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); }
.xs__head { display: flex; align-items: center; gap: var(--space-2); min-height: 28px; }
.xs__head h4 { margin: 0; font-size: var(--text-md); font-weight: 650; color: var(--text); white-space: nowrap; }
.xs__desc { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); color: var(--text-3); }
.xs__actions { margin-left: auto; display: inline-flex; align-items: center; gap: 2px; }
.xs__body { --table-edge: 0px; --table-head-bg: var(--surface); min-height: 0; max-height: min(300px, 40vh); overflow: auto; }
/* 180px = 表头 + 4 行 36px 表格行：容纳额度与 Token 结构栏而不留大片空白，更多行在栏内滚动 */
.is-fixed .xs__body { height: min(180px, 40vh); }
</style>
