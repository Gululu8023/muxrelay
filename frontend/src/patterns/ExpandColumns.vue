<script setup lang="ts">
/**
 * 表格展开区的分栏容器：内放若干 ExpandSection（白底细边小面板），栏间留 12px 间距。
 * 展开区底色带强调色（UTable），白底面板在其上界限清楚；面板不加阴影、标题小号，不形成「表格里的卡片」。
 * cols 为 grid-template-columns，缺省等分；1280 以下改为纵向堆叠。
 */
defineProps<{ cols?: string }>()
</script>

<template>
  <div class="xc" :style="cols ? { '--cols': cols } : undefined"><slot /></div>
</template>

<style scoped>
.xc { display: grid; grid-template-columns: var(--cols, repeat(auto-fit, minmax(0, 1fr))); gap: var(--space-3); align-items: stretch; }
@media (max-width: 1280px) { .xc { grid-template-columns: minmax(0, 1fr); } }
</style>
