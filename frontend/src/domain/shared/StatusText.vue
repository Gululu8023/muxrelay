<script setup lang="ts">
import type { Tone } from '@/ui'

/**
 * 行内状态：文字 + 状态圆点，不用胶囊。圆点与文字同色，正常状态也着绿色，
 * 让状态列有明确的视觉重心；中性状态（停用、取消）用灰色。
 * emphasis 为兼容旧调用保留，不再改变样式。文案走默认插槽或 label。
 */
defineProps<{ tone: Tone, label?: string, emphasis?: boolean }>()
</script>

<template>
  <span class="st" :class="`is-${tone}`"><i /><slot>{{ label }}</slot></span>
</template>

<style scoped>
.st { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; font-size: var(--text-sm); white-space: nowrap; color: var(--text-2); }
.st i { width: 7px; height: 7px; border-radius: 50%; background: currentColor; flex: none; }
.is-ok { color: var(--ok); } .is-warn { color: var(--warn); } .is-danger { color: var(--danger); }
.is-info { color: var(--info); } .is-accent { color: var(--accent-text); } .is-neutral { color: var(--text-3); }
</style>
