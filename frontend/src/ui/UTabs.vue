<script setup lang="ts" generic="V extends string">
defineProps<{ items: { value: V, label: string, count?: number }[] }>()
const model = defineModel<V>({ required: true })
</script>

<template>
  <div class="u-tabs" role="tablist">
    <button
      v-for="t in items" :key="t.value" type="button" role="tab"
      class="u-tabs__tab" :class="{ 'is-on': model === t.value }" :aria-selected="model === t.value"
      @click="model = t.value"
    >
      {{ t.label }}
      <span v-if="t.count != null" class="u-tabs__count num">{{ t.count }}</span>
    </button>
  </div>
</template>

<style scoped>
.u-tabs { display: flex; gap: var(--space-4); }
.u-tabs__tab {
  position: relative; display: inline-flex; align-items: center; gap: 6px; height: 38px; padding: 0;
  border: 0; background: none; color: var(--text-2); font-weight: 550; cursor: pointer;
}
.u-tabs__tab:hover { color: var(--text); }
.u-tabs__tab.is-on { color: var(--accent-text); }
.u-tabs__tab.is-on::after {
  content: ''; position: absolute; left: 0; right: 0; bottom: -1px; height: 2px; background: var(--accent); border-radius: 2px;
}
.u-tabs__count { font-size: var(--text-xs); padding: 0 6px; border-radius: var(--radius-pill); background: var(--surface-2); color: var(--text-2); }
</style>
