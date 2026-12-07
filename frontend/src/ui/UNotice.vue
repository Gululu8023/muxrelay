<script setup lang="ts">
import { CircleAlert, CircleCheck, Info, TriangleAlert } from '@lucide/vue'

/**
 * 提示条：全站唯一的内联提示样式（告警、说明、结果）。
 * 标题可省略；操作按钮放 actions 插槽，位于右侧。
 */
const props = withDefaults(defineProps<{ tone?: 'info' | 'ok' | 'warn' | 'danger', title?: string }>(), { tone: 'info' })
const icons = { info: Info, ok: CircleCheck, warn: TriangleAlert, danger: CircleAlert }
</script>

<template>
  <div class="u-notice" :class="`is-${props.tone}`" :role="props.tone === 'danger' || props.tone === 'warn' ? 'alert' : 'status'">
    <component :is="icons[props.tone]" :size="16" class="u-notice__icon" />
    <div class="u-notice__text">
      <b v-if="title">{{ title }}</b>
      <span><slot /></span>
    </div>
    <div v-if="$slots.actions" class="u-notice__actions"><slot name="actions" /></div>
  </div>
</template>

<style scoped>
.u-notice { display: flex; align-items: flex-start; gap: 10px; padding: 10px var(--space-3); border-radius: var(--radius-md); font-size: var(--text-sm); }
.u-notice__icon { flex: none; margin-top: 2px; }
.u-notice__text { flex: 1; min-width: 0; display: grid; gap: 2px; color: var(--text); }
.u-notice__text b { font-weight: 650; }
.u-notice__text span { color: var(--text-2); }
.u-notice__actions { flex: none; display: flex; gap: var(--space-2); }
.is-info { background: var(--info-soft); } .is-info .u-notice__icon { color: var(--info); }
.is-ok { background: var(--ok-soft); } .is-ok .u-notice__icon { color: var(--ok); }
.is-warn { background: var(--warn-soft); } .is-warn .u-notice__icon { color: var(--warn); }
.is-danger { background: var(--danger-soft); } .is-danger .u-notice__icon { color: var(--danger); }
</style>
