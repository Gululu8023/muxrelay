<script setup lang="ts">
import type { Tone } from './types'

/** dot 仅为兼容既有调用，不再渲染圆点：状态由淡底色与同色文字表达。 */
withDefaults(defineProps<{ tone?: Tone, dot?: boolean }>(), { tone: 'neutral' })
</script>

<template>
  <span class="u-badge" :class="`u-badge--${tone}`">
    <slot />
  </span>
</template>

<style scoped>
.u-badge {
  display: inline-flex; align-items: center; gap: 6px; height: 22px; padding: 0 9px;
  border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 600; white-space: nowrap;
}
.u-badge--neutral { background: var(--surface-2); color: var(--text-2); }
.u-badge--ok { background: var(--ok-soft); color: var(--ok); }
.u-badge--warn { background: var(--warn-soft); color: var(--warn); }
.u-badge--danger { background: var(--danger-soft); color: var(--danger); }
.u-badge--info { background: var(--info-soft); color: var(--info); }
.u-badge--accent { background: var(--accent-soft); color: var(--accent-text); }
</style>
