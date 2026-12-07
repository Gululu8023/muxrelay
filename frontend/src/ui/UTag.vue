<script setup lang="ts">
import { t } from '@/i18n'
import { X } from '@lucide/vue'

/** 可移除标签：显示当前生效的筛选条件。 */
defineProps<{ label: string, value: string }>()
const emit = defineEmits<{ remove: [] }>()
</script>

<template>
  <span class="u-tag">
    <span class="faint">{{ label }}</span>
    <b>{{ value }}</b>
    <button type="button" :aria-label="t('console.removeFilter', { label, value })" @click="emit('remove')"><X :size="12" /></button>
  </span>
</template>

<style scoped>
.u-tag {
  display: inline-flex; align-items: center; gap: 6px; height: calc(var(--control-h) - 4px); padding: 0 4px 0 10px;
  background: var(--accent-soft); border: 1px solid var(--accent-soft-strong); border-radius: var(--radius-pill);
  color: var(--accent-text); font-size: var(--text-sm);
}
.u-tag .faint { color: inherit; opacity: 0.7; }
b { font-weight: 600; font-family: var(--font-mono); font-size: var(--text-xs); }
button { display: grid; place-items: center; width: 20px; height: 20px; border: 0; border-radius: 50%; background: none; color: inherit; cursor: pointer; }
button:hover { background: var(--accent-soft-strong); }
</style>
