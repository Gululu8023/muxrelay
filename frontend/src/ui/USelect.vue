<script setup lang="ts" generic="V extends string">
import { Check, ChevronDown } from '@lucide/vue'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { floatingLeft } from './floating'

/**
 * 下拉选择：自绘浮层（不使用浏览器原生 select，样式随主题）。
 * 浮层 Teleport 到 body 并 fixed 定位，不被表格或卡片裁切；宽度不小于触发按钮，
 * 右侧放不下（含越出所在弹窗）时向左展开，见 floatingLeft。
 * 选项带 group 时按相邻的同组选项显示分组标题，调用方负责把同组选项排在一起。
 * 键盘：上下移动、回车选中、Esc 关闭。
 */
const props = defineProps<{ options: { label: string, value: V, group?: string }[], ariaLabel?: string, disabled?: boolean }>()
const model = defineModel<V>({ required: true })
const emit = defineEmits<{ opened: [] }>()

const open = ref(false)
const active = ref(0)
const trigger = ref<HTMLButtonElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const pos = ref({ top: 0, left: 0, minWidth: 0 })
const current = computed(() => props.options.find(o => o.value === model.value))
watch(() => props.options.length, length => { active.value = Math.min(active.value, Math.max(0, length - 1)) })

async function show() {
  if (props.disabled)
    return
  const t = trigger.value!.getBoundingClientRect()
  pos.value = { top: t.bottom + 4, left: t.left, minWidth: t.width }
  active.value = Math.max(0, props.options.findIndex(o => o.value === model.value))
  open.value = true
  emit('opened')
  await nextTick()
  position()
  document.addEventListener('mousedown', onOutside, true)
  window.addEventListener('scroll', onScroll, true)
  window.addEventListener('resize', hide)
}
function position() {
  const t = trigger.value?.getBoundingClientRect(), p = panel.value?.getBoundingClientRect()
  if (!t || !p) return
  const top = t.bottom + 4 + p.height > window.innerHeight ? Math.max(8, t.top - 4 - p.height) : t.bottom + 4
  pos.value = { top, left: floatingLeft(trigger.value!, p.width), minWidth: t.width }
}
// 远程选项到达后面板会变高，重新定位以保持在视口内。
const resize = new ResizeObserver(position)
watch(panel, value => { resize.disconnect(); if (value) resize.observe(value) })
function hide() {
  open.value = false
  document.removeEventListener('mousedown', onOutside, true)
  window.removeEventListener('scroll', onScroll, true)
  window.removeEventListener('resize', hide)
}
/** 浮层自身滚动不应关闭，其他容器滚动才关闭（避免错位） */
function onScroll(e: Event) {
  if (!panel.value?.contains(e.target as Node))
    hide()
}
function onOutside(e: MouseEvent) {
  const n = e.target as Node
  if (!panel.value?.contains(n) && !trigger.value?.contains(n))
    hide()
}
function pick(v: V) {
  model.value = v
  hide()
  trigger.value?.focus()
}
function onKey(e: KeyboardEvent) {
  if (!open.value) {
    if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
      e.preventDefault()
      void show()
    }
    return
  }
  const n = props.options.length
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    active.value = (active.value + 1) % n
  }
  else if (e.key === 'ArrowUp') {
    e.preventDefault()
    active.value = (active.value - 1 + n) % n
  }
  else if (e.key === 'Enter') {
    e.preventDefault()
    pick(props.options[active.value]!.value)
  }
  else if (e.key === 'Escape') {
    e.stopPropagation()
    hide()
  }
  else if (e.key === 'Tab') {
    hide()
  }
}
onBeforeUnmount(() => { hide(); resize.disconnect() })
</script>

<template>
  <span class="u-select" :class="{ 'is-open': open, 'is-disabled': disabled }">
    <button
      ref="trigger" type="button" class="u-select__btn" :aria-label="ariaLabel" aria-haspopup="listbox" :aria-expanded="open"
      :disabled="disabled" @click="open ? hide() : show()" @keydown="onKey"
    >
      <slot name="icon" />
      <span class="u-select__text">{{ current?.label ?? '' }}</span>
      <ChevronDown :size="14" class="u-select__arrow" aria-hidden="true" />
    </button>
    <Teleport to="body">
      <ul v-if="open" ref="panel" class="u-select__panel" role="listbox" :style="{ top: `${pos.top}px`, left: `${pos.left}px`, minWidth: `${pos.minWidth}px` }" @keydown.esc.stop="hide">
        <li v-if="$slots.header" role="presentation" class="u-select__tools"><slot name="header" /></li>
        <template v-for="(o, i) in options" :key="o.value">
          <li v-if="o.group && o.group !== options[i - 1]?.group" role="presentation" class="u-select__group" @mousedown.prevent><slot name="group" :group="o.group">{{ o.group }}</slot></li>
          <li
            role="option" :aria-selected="o.value === model"
            :class="{ 'is-active': i === active, 'is-selected': o.value === model }" @mouseenter="active = i" @mousedown.prevent="pick(o.value)"
          >
            <span>{{ o.label }}</span>
            <Check v-if="o.value === model" :size="14" />
          </li>
        </template>
        <li v-if="$slots.footer" role="presentation" class="u-select__tools"><slot name="footer" /></li>
      </ul>
    </Teleport>
  </span>
</template>

<style scoped>
.u-select { position: relative; display: inline-flex; min-width: 0; }
.u-select__btn {
  display: flex; align-items: center; gap: 8px; width: 100%; height: var(--control-h); padding: 0 10px 0 var(--space-3);
  background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md);
  font: inherit; text-align: left; cursor: pointer; min-width: 0;
}
.u-select__btn:hover { background: var(--surface-hover); }
.u-select__btn:focus-visible, .is-open .u-select__btn { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); outline: 0; }
.is-disabled .u-select__btn { opacity: 0.6; cursor: not-allowed; }
.u-select__text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.u-select__arrow { flex: none; color: var(--text-3); transition: transform var(--dur-fast) var(--ease); }
.is-open .u-select__arrow { transform: rotate(180deg); }
</style>

<style>
.u-select__panel {
  position: fixed; z-index: var(--z-overlay); margin: 0; padding: 4px; list-style: none; max-height: 280px; overflow: auto;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); font-size: var(--text-md);
}
.u-select__panel li { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 7px 10px; border-radius: var(--radius-sm); cursor: pointer; white-space: nowrap; color: var(--text); }
.u-select__panel li.is-active { background: var(--surface-hover); }
.u-select__panel li.is-selected { color: var(--accent-text); font-weight: 600; }
.u-select__panel li.u-select__group { justify-content: flex-start; gap: 6px; cursor: default; color: var(--text-3); font-size: var(--text-sm); font-weight: 600; }
.u-select__panel li.u-select__tools { cursor: default; white-space: normal; }
</style>
