<script setup lang="ts">
import { t } from '@/i18n'
import { Undo2 } from '@lucide/vue'

/**
 * 设置行：设置页的基本单元。左侧名称加一行较轻的说明，右侧小号控件，行与行之间有分隔线。
 * 数字框固定 100~140px、右对齐、单位紧跟数字；分段控件、开关、下拉按内容宽度。
 * 修改过的项左侧显示强调条并提供单项撤销。
 * dimmed 表示当前选项下不生效：行仍然占位、控件应同时禁用，切换选项不改变卡片高度；
 * 说明文字此时写清「仅在什么情况下生效」。
 * 行高统一（--set-row-h），放进 SettingGrid 时整页对齐；full 让该行在网格里占满两列。
 * 需要整行宽度的控件（多行文本等）放进 `below` 插槽，显示在该行下方。
 */
defineProps<{ id: string, label: string, description?: string, changed?: boolean, dimmed?: boolean, full?: boolean, required?: boolean }>()
const emit = defineEmits<{ undo: [] }>()
</script>

<template>
  <div :id="`setting-${id}`" class="sr" :class="{ 'is-changed': changed, 'is-dimmed': dimmed, 'is-full': full }">
    <div class="sr__main">
      <div class="sr__text">
        <div class="sr__label">
          {{ label }}<i v-if="required" class="sr__req" aria-hidden="true">*</i>
          <slot name="tag" />
        </div>
        <p v-if="description">{{ description }}</p>
      </div>
      <div class="sr__control">
        <button v-if="changed" type="button" class="sr__undo" :aria-label="t('console.undoField')" :title="t('console.undoField')" @click="emit('undo')"><Undo2 :size="14" /></button>
        <slot />
      </div>
    </div>
    <div v-if="$slots.below" class="sr__below"><slot name="below" /></div>
  </div>
</template>

<style scoped>
.sr { position: relative; display: flex; flex-direction: column; justify-content: center; min-width: 0; min-height: var(--set-row-h, 68px); padding: var(--space-3) var(--pad-card); border-top: 1px solid var(--line); transition: opacity var(--dur) var(--ease), background var(--dur) var(--ease); }
.sr:first-child { border-top: 0; }
.sr.is-changed { background: var(--accent-soft); }
.sr.is-changed::before { content: ''; position: absolute; left: 0; top: 8px; bottom: 8px; width: 3px; border-radius: 2px; background: var(--accent); }
.sr.is-dimmed { opacity: 0.5; }
.sr__main { display: flex; align-items: center; gap: var(--space-4); min-height: var(--control-h); }
.sr__text { flex: 1; min-width: 0; }
.sr__label { display: flex; align-items: center; gap: 8px; font-weight: 550; }
.sr__req { margin-left: -4px; color: var(--danger); font-style: normal; }
.sr.is-full .sr__text { flex: 0 0 260px; }
.sr.is-full .sr__control { flex: 1; justify-content: flex-start; }
.sr.is-full .sr__control > :deep(.u-input) { width: 100%; max-width: 720px; }
p { margin-top: 2px; color: var(--text-3); font-size: var(--fs-hint); }
.sr__control { display: flex; align-items: center; gap: var(--space-2); flex: none; justify-content: flex-end; }
.sr__control > :deep(.u-input) { width: 128px; }
.sr__control > :deep(.u-input.is-wide) { width: 240px; }
.sr__control > :deep(.u-input.is-xl) { width: 340px; }
.sr__below { margin-top: var(--space-3); }
.sr__undo { display: grid; place-items: center; flex: none; width: 24px; height: 24px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text-3); cursor: pointer; }
.sr__undo:hover { background: var(--surface-hover); color: var(--text); }
</style>
