<script setup lang="ts" generic="V extends string">
/**
 * 分段控件。选项可带图标：
 *  - icon：图标组件（如 lucide），以 size=14 渲染；
 *  - 或用作用域插槽 `icon`（参数 option）自绘，例如平台品牌图标。
 */
defineProps<{ options: { label: string, value: V, icon?: object }[], size?: 'sm' | 'md', ariaLabel?: string }>()
const model = defineModel<V>({ required: true })
</script>

<template>
  <div class="u-seg" :class="`u-seg--${size ?? 'md'}`" role="group" :aria-label="ariaLabel">
    <button
      v-for="o in options" :key="o.value" type="button"
      class="u-seg__item" :class="{ 'is-on': model === o.value }"
      :aria-pressed="model === o.value" @click="model = o.value"
    >
      <slot name="icon" :option="o"><component :is="o.icon" v-if="o.icon" :size="14" /></slot>
      {{ o.label }}
    </button>
  </div>
</template>

<style scoped>
.u-seg { display: inline-flex; box-sizing: border-box; height: var(--control-h); padding: 2px; background: var(--track); border: 1px solid var(--line); border-radius: var(--radius-md); gap: 2px; }
.u-seg--sm { height: calc(var(--control-h) - 4px); }
.u-seg__item {
  display: inline-flex; align-items: center; gap: 6px;
  height: 100%; padding: 0 12px; border: 0; border-radius: calc(var(--radius-md) - 3px);
  background: transparent; color: var(--text-2); font-size: var(--text-sm); font-weight: 550; cursor: pointer;
}
/* 卡片标题栏里的小号按钮组只用文字：选项统一最小宽度、文字居中，
   同样选项数的按钮组（如使用趋势与延迟卡）宽度一致，不因去掉图标显得局促 */
.u-seg--sm .u-seg__item { justify-content: center; min-width: 56px; padding: 0 12px; }
.u-seg__item:hover { color: var(--text); }
.u-seg__item.is-on { background: var(--surface); color: var(--text); box-shadow: var(--shadow-1), 0 0 0 1px var(--line); }
</style>
