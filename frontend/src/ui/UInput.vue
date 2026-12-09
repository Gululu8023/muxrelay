<script setup lang="ts">
import { X } from '@lucide/vue'
import type { StyleValue } from 'vue'
import { t } from '@/i18n'

defineOptions({ inheritAttrs: false })

/**
 * 输入框。
 *  - unlimitedHint：留空即「不限」时显示文字占位；继承默认值的字段应提供自己的 placeholder。
 *  - unit：单位紧跟数字（小号灰字），不放在框最右端
 *  - align="end"：数字右对齐（设置行里的数字框）
 *  - autocomplete：业务输入默认 off；登录显式使用 username/current-password，外部凭据使用 new-password，避免复用站点登录密码。
 */
const props = defineProps<{
  placeholder?: string, clearable?: boolean, type?: string, ariaLabel?: string, mono?: boolean, disabled?: boolean
  unlimitedHint?: boolean, unit?: string, align?: 'start' | 'end', autocomplete?: string
}>()
// 原生 number 输入的 v-model 会自动转成数字；组件仍统一向调用方回传字符串。
const model = defineModel<string>({ default: '', set: value => String(value) })
</script>

<template>
  <label class="u-input" :class="[$attrs.class, { 'is-disabled': disabled, 'is-end': align === 'end' }]" :style="$attrs.style as StyleValue">
    <span v-if="$slots.icon" class="u-input__icon"><slot name="icon" /></span>
    <input v-bind="Object.fromEntries(Object.entries($attrs).filter(([key]) => key !== 'class' && key !== 'style'))" v-model="model" :type="type ?? 'text'" :autocomplete="autocomplete ?? 'off'" :placeholder="placeholder ?? (unlimitedHint ? t('console.unlimited') : undefined)" :aria-label="ariaLabel" :disabled="disabled" :class="{ mono }">
    <span v-if="unit" class="u-input__unit">{{ unit }}</span>
    <button v-if="clearable && model" type="button" class="u-input__clear" :aria-label="t('console.clear')" @click.prevent="model = ''">
      <X :size="13" />
    </button>
    <span v-if="$slots.suffix" class="u-input__suffix"><slot name="suffix" /></span>
  </label>
</template>

<style scoped>
.u-input {
  position: relative; display: flex; align-items: center; gap: 6px; height: var(--control-h); padding: 0 var(--space-3);
  background: var(--surface); border: 1px solid var(--line-strong); border-radius: var(--radius-md); color: var(--text-3);
  transition: border-color var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease);
}
.u-input:focus-within { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
/* 禁用态比正常态更轻：不加灰色填充，只降低边框与文字对比 */
.u-input.is-disabled { background: var(--surface); border-color: var(--line); color: var(--text-3); cursor: not-allowed; }
.u-input.is-disabled input { color: var(--text-3); cursor: not-allowed; }
.u-input__icon { display: grid; place-items: center; }
input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; color: var(--text); font: inherit; }
.is-end input { text-align: right; }
input::placeholder { color: var(--text-3); }
/* 搜索框保留原有组件清空按钮，避免与浏览器自带的清空按钮重复。 */
input[type="search"]::-webkit-search-cancel-button { appearance: none; }
.u-input__unit { flex: none; font-size: var(--text-xs); color: var(--text-3); }
.u-input__clear { display: grid; place-items: center; border: 0; background: none; color: var(--text-3); cursor: pointer; padding: 2px; }
.u-input__clear:hover { color: var(--text); }
.u-input__suffix { display: inline-flex; }
</style>
