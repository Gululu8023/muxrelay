<script setup lang="ts">
/**
 * 列表页工具栏：左侧筛选（搜索、状态下拉），右侧操作（添加、列设置）。
 * 控件宽度全站统一：搜索 280，下拉 160（窄容器下可收缩）。选中项出现时批量条追加在其下方。
 */
</script>

<template>
  <div class="lt">
    <div class="lt__filters"><slot name="filters" /></div>
    <div class="lt__actions"><slot name="actions" /></div>
  </div>
</template>

<style scoped>
.lt { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; min-height: calc(var(--control-h) + 2px); }
.lt__filters { display: flex; align-items: center; gap: var(--space-2); flex-wrap: wrap; flex: 1; min-width: 0; }
.lt__filters :deep(.u-input) { width: 280px; max-width: 100%; }
.lt__filters :deep(.u-select) { width: 160px; max-width: 100%; }
.lt__actions { display: flex; align-items: center; gap: var(--space-2); margin-left: auto; }
</style>
