<script setup lang="ts">
import { X } from '@lucide/vue'
import { t } from '@/i18n'

/** 批量操作条：放在列表面板的 bulk 插槽里，显示已选数量与批量操作，不占用工具栏。 */
defineProps<{ count: number }>()
const emit = defineEmits<{ clear: [] }>()
</script>

<template>
  <div class="bb" role="region" :aria-label="t('console.actions')">
    <span class="bb__count">{{ t('console.selected', { count }) }}</span>
    <button type="button" class="bb__clear" @click="emit('clear')"><X :size="13" />{{ t('console.clear') }}</button>
    <div class="bb__actions"><slot /></div>
  </div>
</template>

<style scoped>
.bb { display: flex; align-items: center; gap: var(--space-3); padding: 6px var(--space-5); background: var(--accent-soft); color: var(--accent-text); min-height: 44px; }
.bb__count { font-weight: 550; }
.bb__clear { display: inline-flex; align-items: center; gap: 4px; border: 0; background: none; color: inherit; font-size: var(--text-sm); cursor: pointer; opacity: 0.8; }
.bb__clear:hover { opacity: 1; }
.bb__actions { display: flex; gap: var(--space-2); margin-left: auto; }
</style>
