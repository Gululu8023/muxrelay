<script setup lang="ts">
/**
 * 设置行网格：把卡片里的 SettingRow 排成两列，行高统一（--set-row-h），整页的控件落在两条竖线上。
 * 卡片一律全宽纵向堆叠，高度 = 行数 × 行高，不再靠两张卡互相拉齐，切换选项也不会改变高度
 * （按条件生效的行用 SettingRow 的 dimmed 保留位置，不用 v-if 隐藏）。
 * 奇数个行时最后一格留空，这是有意的占位。容器窄于 1100px 时退为单列。
 * title 为可选的小节标题，用于一张卡片里分几组设置。
 */
defineProps<{ title?: string }>()
</script>

<template>
  <section class="sg-wrap">
    <h4 v-if="title" class="sg__title">{{ title }}</h4>
    <div class="sg"><slot /></div>
  </section>
</template>

<style scoped>
.sg-wrap { container-type: inline-size; }
.sg-wrap + .sg-wrap { border-top: 1px solid var(--line); }
.sg__title { margin: 0; padding: var(--space-3) var(--pad-card) 0; font-size: var(--text-xs); font-weight: 600; color: var(--text-3); }
.sg { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); }
.sg > :deep(.sr) { border-top: 1px solid var(--line); }
.sg > :deep(.sr:nth-child(-n + 2)) { border-top: 0; }
.sg > :deep(.sr:nth-child(even)) { border-left: 1px solid var(--line); }
.sg > :deep(.sr.is-full) { grid-column: 1 / -1; border-left: 0; }
/* 整行之后的那一行：nth-child 规则按位置去掉了它的上分隔线，这里补回 */
.sg > :deep(.sr.is-full + .sr), .sg > :deep(.sr.is-full + .sr + .sr) { border-top: 1px solid var(--line); }
@container (max-width: 1100px) {
  .sg { grid-template-columns: 1fr; }
  .sg > :deep(.sr:nth-child(2)) { border-top: 1px solid var(--line); }
  .sg > :deep(.sr:nth-child(even)) { border-left: 0; }
}
</style>
