<script setup lang="ts">
/** 键值详情列表：抽屉里展示实体属性。值通过默认插槽自定义。 */
defineProps<{ items: { key?: string, label: string }[] }>()
</script>

<template>
  <dl class="dl">
    <template v-for="(it, i) in items" :key="it.key ?? it.label">
      <dt :title="it.label">{{ it.label }}</dt>
      <dd><slot :item="it" :index="i" /></dd>
    </template>
  </dl>
</template>

<style scoped>
.dl { display: grid; grid-template-columns: 112px 1fr; margin: 0; }
dt, dd { margin: 0; padding: 9px 0; border-bottom: 1px solid var(--line); min-width: 0; }
dt { color: var(--text-2); font-size: var(--text-sm); }
dd { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
</style>
