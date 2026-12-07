<script setup lang="ts">
import { LoaderCircle } from '@lucide/vue'

withDefaults(defineProps<{
  variant?: 'primary' | 'secondary' | 'ghost' | 'danger'
  size?: 'sm' | 'md'
  loading?: boolean
  disabled?: boolean
  type?: 'button' | 'submit'
}>(), { variant: 'secondary', size: 'md', type: 'button' })
</script>

<template>
  <button
    class="u-btn"
    :class="[`u-btn--${variant}`, `u-btn--${size}`]"
    :type="type"
    :disabled="disabled || loading"
    :aria-busy="loading || undefined"
  >
    <LoaderCircle v-if="loading" class="u-btn__spin" :size="14" />
    <slot v-else name="icon" />
    <slot />
  </button>
</template>

<style scoped>
.u-btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  height: var(--control-h); padding: 0 var(--space-3);
  border: 1px solid transparent; border-radius: var(--radius-md);
  font-weight: 550; font-size: var(--text-md); white-space: nowrap; cursor: pointer;
  transition: background var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
}
.u-btn--sm { height: calc(var(--control-h) - 6px); padding: 0 10px; font-size: var(--text-sm); }
.u-btn:disabled { opacity: 0.5; cursor: not-allowed; }
/* 禁用的主按钮改为中性灰：半透明强调色看起来像「浅色主按钮」，看不出不能点 */
.u-btn--primary:disabled { opacity: 1; background: var(--track); color: var(--text-3); box-shadow: inset 0 0 0 1px var(--line); }
.u-btn--primary { background: var(--accent); color: var(--accent-contrast); }
.u-btn--primary:hover:not(:disabled) { background: var(--accent-hover); }
.u-btn--secondary { background: var(--surface); border-color: var(--line-strong); color: var(--text); }
.u-btn--secondary:hover:not(:disabled) { background: var(--surface-hover); }
.u-btn--ghost { background: transparent; color: var(--text-2); }
.u-btn--ghost:hover:not(:disabled) { background: var(--surface-hover); color: var(--text); }
.u-btn--danger { background: var(--danger-soft); color: var(--danger); }
.u-btn--danger:hover:not(:disabled) { background: color-mix(in srgb, var(--danger) 22%, transparent); }
.u-btn__spin { animation: spin 0.8s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
