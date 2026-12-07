<script setup lang="ts">
/**
 * 图标按钮。tone 用于行内操作按功能着色（固定映射见 ACTION_TONE）：
 * 静止时颜色比语义色淡一档（向 --text-2 混合），悬停加深并出现淡底色。
 */
withDefaults(defineProps<{
  label: string
  size?: 'sm' | 'md'
  tone?: 'neutral' | 'danger' | 'accent' | 'info' | 'warn' | 'ok'
  pressed?: boolean
  disabled?: boolean
}>(), { size: 'md', tone: 'neutral' })
</script>

<template>
  <button
    class="u-ib"
    :class="[`u-ib--${size}`, `u-ib--${tone}`, { 'is-pressed': pressed }]"
    type="button"
    :aria-label="label"
    :title="label"
    :aria-pressed="pressed"
    :disabled="disabled"
  >
    <slot />
  </button>
</template>

<style scoped>
.u-ib {
  display: inline-grid; place-items: center; flex: none;
  width: var(--control-h); height: var(--control-h);
  border: 0; border-radius: var(--radius-md); background: transparent;
  color: var(--text-2); cursor: pointer;
  transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
}
.u-ib--sm { width: calc(var(--control-h) - 6px); height: calc(var(--control-h) - 6px); }
.u-ib:hover:not(:disabled), .u-ib.is-pressed { background: var(--surface-hover); color: var(--text); }
.u-ib--accent { color: color-mix(in srgb, var(--accent-text) 85%, var(--text-2)); }
.u-ib--danger { color: color-mix(in srgb, var(--danger) 85%, var(--text-2)); }
.u-ib--info { color: color-mix(in srgb, var(--info) 85%, var(--text-2)); }
.u-ib--warn { color: color-mix(in srgb, var(--warn) 85%, var(--text-2)); }
.u-ib--ok { color: color-mix(in srgb, var(--ok) 85%, var(--text-2)); }
.u-ib--danger:hover:not(:disabled) { background: var(--danger-soft); color: var(--danger); }
.u-ib--info:hover:not(:disabled) { background: var(--info-soft); color: var(--info); }
.u-ib--warn:hover:not(:disabled) { background: var(--warn-soft); color: var(--warn); }
.u-ib--ok:hover:not(:disabled) { background: var(--ok-soft); color: var(--ok); }
.u-ib--accent:hover:not(:disabled) { background: var(--accent-soft); color: var(--accent-text); }
.u-ib:disabled { opacity: 0.45; cursor: not-allowed; }
</style>
