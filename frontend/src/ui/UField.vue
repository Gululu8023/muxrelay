<script setup lang="ts">
import { Info } from '@lucide/vue'
import UPopover from './UPopover.vue'

/**
 * 表单项：标签固定在控件上方，标签长度不影响布局（三种语言下标签长短不同）。
 * 控件下方不放任何文字，字段高度恒定，两栏网格里左右字段始终平齐：
 *   hint  补充说明收进标签旁的 ⓘ，悬停 / 点击查看（能不写就不写；必须写才放这里）；
 *   error 校验错误显示在标签行右侧（红色单行，过长截断，悬停看全文），不撑高字段；
 *   warning 不阻止提交的提醒，位置同 error、用警告色，有 error 时让位于 error。
 * 控件宽度只有两档，同一表单里的控件右边缘一致：
 *   标准档（num / sm / md 都归此档）：取 min(所在列宽, 400)，两栏表单里即填满列宽、右边缘一致，随列收缩
 *   full 整行：Cron、URL 等长文本
 * num / sm / md 仅为兼容既有调用，渲染相同。span 用于在两栏网格（UFormGrid）里独占一整行。
 */
withDefaults(defineProps<{
  label: string
  hint?: string
  error?: string
  warning?: string
  width?: 'num' | 'sm' | 'md' | 'full'
  required?: boolean
  span?: boolean
}>(), { width: 'full' })
</script>

<template>
  <div class="u-field" :class="{ 'is-span': span, 'has-error': !!error }">
    <div class="u-field__head">
      <span class="u-field__label">{{ label }}<i v-if="required" aria-hidden="true">*</i></span>
      <UPopover v-if="hint && !error">
        <template #trigger><span class="u-field__tip" role="img" :aria-label="hint"><Info :size="13" /></span></template>
        <p class="u-field__tipbody">{{ hint }}</p>
      </UPopover>
      <span v-if="error" class="u-field__error" role="alert" :title="error">{{ error }}</span>
      <span v-else-if="warning" class="u-field__error is-warn" role="status" :title="warning">{{ warning }}</span>
    </div>
    <div class="u-field__ctl" :class="`w-${width}`"><slot /></div>
  </div>
</template>

<style scoped>
.u-field { display: grid; gap: 6px; min-width: 0; align-content: start; }
.u-field.is-span { grid-column: 1 / -1; }
.u-field__head { display: flex; align-items: center; gap: 6px; min-width: 0; height: 18px; }
.u-field__label { font-size: var(--text-sm); font-weight: 500; color: var(--text-2); white-space: nowrap; }
.u-field__label i { margin-left: 3px; color: var(--danger); font-style: normal; }
.u-field__tip { display: inline-flex; color: var(--text-3); cursor: pointer; }
.u-field__tip:hover { color: var(--text-2); }
.u-field__tipbody { margin: 0; max-width: 260px; font-size: var(--text-sm); line-height: 1.5; color: var(--text-2); }
.u-field__error { margin-left: auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--fs-hint); color: var(--danger); }
.u-field__error.is-warn { color: var(--warn); }
.u-field__ctl { min-width: 0; }
.w-num, .w-sm, .w-md { max-width: 400px; }
.u-field__ctl > :deep(.u-seg) { height: var(--control-h); box-sizing: border-box; align-items: center; }
.w-full { max-width: none; }
.u-field__ctl > :deep(.u-select), .u-field__ctl > :deep(.u-select select), .u-field__ctl > :deep(.u-input) { width: 100%; }
</style>
