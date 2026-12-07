<script setup lang="ts">
import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from '@lucide/vue'
import { useToast } from '@/composables/useToast'
import { t as translate } from '@/i18n'

const { toasts, dismiss } = useToast()
const icons = { info: Info, success: CircleCheck, warning: TriangleAlert, danger: CircleAlert }
</script>

<template>
  <Teleport to="body">
    <div class="u-toasts" aria-live="polite">
      <TransitionGroup name="u-toast">
        <div v-for="t in toasts" :key="t.id" class="u-toast" :class="`is-${t.tone}`" role="status">
          <component :is="icons[t.tone]" :size="16" class="u-toast__icon" />
          <span>{{ t.text }}</span>
          <button type="button" :aria-label="translate('console.close')" @click="dismiss(t.id)"><X :size="13" /></button>
        </div>
      </TransitionGroup>
    </div>
  </Teleport>
</template>

<style scoped>
.u-toasts { position: fixed; top: calc(var(--topbar-h) + 8px); right: var(--space-4); z-index: var(--z-toast); display: grid; gap: 8px; width: 320px; }
.u-toast {
  display: flex; align-items: center; gap: 10px; padding: 10px 12px; background: var(--surface);
  border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); font-size: var(--text-md);
}
.u-toast span { flex: 1; }
.u-toast button { display: grid; border: 0; background: none; color: var(--text-3); cursor: pointer; }
.is-info .u-toast__icon { color: var(--info); }
.is-success .u-toast__icon { color: var(--ok); }
.is-warning .u-toast__icon { color: var(--warn); }
.is-danger .u-toast__icon { color: var(--danger); }
.u-toast-enter-active, .u-toast-leave-active { transition: transform var(--dur) var(--ease), opacity var(--dur) var(--ease); }
.u-toast-enter-from, .u-toast-leave-to { transform: translateX(16px); opacity: 0; }
</style>
