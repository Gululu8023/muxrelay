<script setup lang="ts">
/** 表单网格：默认两栏，短字段并排；一组同类数字（如调度系数）可用三栏；窄容器自动变一栏。UField 的 span 让一项独占整行。 */
withDefaults(defineProps<{ columns?: 1 | 2 | 3 }>(), { columns: 2 })
</script>

<template>
  <div class="u-form-grid" :class="`cols-${columns}`"><slot /></div>
</template>

<style scoped>
.u-form-grid { display: grid; gap: var(--space-4) var(--space-4); }
.cols-2 { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.cols-1 { grid-template-columns: 1fr; }
.cols-3 { grid-template-columns: repeat(3, minmax(0, 1fr)); }
@container (max-width: 420px) { .cols-2, .cols-3 { grid-template-columns: 1fr; } }
</style>
