<script setup lang="ts">
import { Inbox } from '@lucide/vue'

/** 空状态：说明现状，并通过 action 插槽给出下一步操作。 */
defineProps<{ title: string, hint?: string }>()
</script>

<template>
  <div class="u-empty">
    <div class="u-empty__icon"><slot name="icon"><Inbox :size="22" /></slot></div>
    <h4>{{ title }}</h4>
    <p v-if="hint">{{ hint }}</p>
    <div v-if="$slots.action" class="u-empty__action"><slot name="action" /></div>
  </div>
</template>

<style scoped>
.u-empty { display: grid; justify-items: center; gap: 6px; padding: var(--space-6) var(--space-4); text-align: center; }
.u-empty__icon { display: grid; place-items: center; width: 44px; height: 44px; border-radius: var(--radius-lg); background: var(--surface-2); color: var(--text-3); }
h4 { margin: 6px 0 0; font-size: var(--fs-title); font-weight: var(--fw-title); }
p { color: var(--text-2); font-size: var(--fs-desc); max-width: 36ch; }
.u-empty__action { margin-top: var(--space-2); }
</style>
