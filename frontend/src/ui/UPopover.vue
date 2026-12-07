<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { floatingLeft } from './floating'

/**
 * 轻量弹层：悬停、聚焦或点击触发，Teleport 到 body 并 fixed 定位，不被表格裁切；右侧放不下（含越出所在弹窗）时向左展开。
 * 用于状态徽标详情等「需要阅读但不值得开弹窗」的内容。触屏通过点击打开，不依赖悬停。
 * wide 用于多分组明细（如请求延迟、费用）：放宽宽度与高度上限，常见内容一屏放下而不出现内部滚动。
 */
const props = withDefaults(defineProps<{ hoverDelay?: number, wide?: boolean }>(), { hoverDelay: 0 })
const open = ref(false)
const emit = defineEmits<{ opened: [] }>()
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const pos = ref({ top: 0, left: 0 })
let timer: number | undefined

async function show() {
  clearTimeout(timer)
  if (open.value)
    return
  open.value = true
  emit('opened')
  await nextTick()
  position()
}
function position() {
  const t = trigger.value?.getBoundingClientRect()
  const p = panel.value?.getBoundingClientRect()
  if (!t || !p)
    return
  const below = t.bottom + 8 + p.height <= window.innerHeight
  pos.value = {
    top: below ? t.bottom + 8 : Math.max(8, t.top - 8 - p.height),
    left: floatingLeft(trigger.value!, p.width),
  }
}
function hover() {
  clearTimeout(timer)
  timer = window.setTimeout(() => { void show() }, props.hoverDelay)
}
function hide(delay = 120) {
  clearTimeout(timer)
  timer = window.setTimeout(() => { open.value = false }, delay)
}
function toggle() {
  if (open.value)
    open.value = false
  else
    void show()
}
// 真实详情异步到达后尺寸会变化，沿用原型上下翻转规则重新定位，避免内容落出视口。
const resize = new ResizeObserver(position)
watch(panel, value => { resize.disconnect(); if (value) resize.observe(value) })
onBeforeUnmount(() => { clearTimeout(timer); resize.disconnect() })
</script>

<template>
  <span ref="trigger" class="u-pop-trigger" @mouseenter="hover" @mouseleave="hide()" @focusin="show" @focusout="hide()" @click.stop="toggle">
    <slot name="trigger" />
  </span>
  <Teleport to="body">
    <div v-if="open" ref="panel" class="u-pop" :class="{ 'is-wide': wide }" role="tooltip" :style="{ top: `${pos.top}px`, left: `${pos.left}px` }" @mouseenter="show" @mouseleave="hide()">
      <slot />
    </div>
  </Teleport>
</template>

<style scoped>
.u-pop-trigger { display: inline-flex; cursor: pointer; }
.u-pop {
  position: fixed; z-index: var(--z-overlay); width: max-content; max-width: 320px; max-height: min(360px, 60vh); overflow: auto; padding: var(--space-3);
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); font-size: var(--text-sm);
}
.u-pop.is-wide { max-width: min(440px, calc(100vw - 16px)); max-height: min(600px, 85vh); padding: var(--space-4); }
</style>
