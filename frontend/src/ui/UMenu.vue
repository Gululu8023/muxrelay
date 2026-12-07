<script setup lang="ts">
import { Check } from '@lucide/vue'
import { nextTick, onBeforeUnmount, ref } from 'vue'
import type { MenuItem } from './types'

/**
 * 下拉菜单。面板 Teleport 到 body 并用 fixed 定位，避免被表格滚动容器裁切；
 * 空间不足时向上展开。可勾选项选择后保持打开，普通项选择后关闭。
 * 宽度跟随最长一项（120～320px），不留大片空白。
 * 约定：操作菜单每项都配图标，左侧图标列对齐；只有单选列表（如语言）用勾号标出当前项、其余留空。
 * 行内已有按钮的操作不再放进「更多」菜单，避免同一操作两个入口。
 */
const props = withDefaults(defineProps<{ items: MenuItem[], align?: 'start' | 'end' }>(), { align: 'end' })
const emit = defineEmits<{ select: [key: string] }>()

const open = ref(false)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const pos = ref({ top: 0, bottom: 0, left: 0, right: 0, up: false })
const active = ref(-1)

function place() {
  const r = trigger.value?.getBoundingClientRect()
  if (!r)
    return
  const estimated = props.items.length * 32 + 12
  const up = r.bottom + estimated > window.innerHeight && r.top > estimated
  pos.value = {
    top: r.bottom + 6,
    bottom: window.innerHeight - r.top + 6,
    left: r.left,
    right: window.innerWidth - r.right,
    up,
  }
}

function onDocDown(e: PointerEvent) {
  const t = e.target as Node
  if (!panel.value?.contains(t) && !trigger.value?.contains(t))
    close()
}
function onKey(e: KeyboardEvent) {
  const enabled = props.items.map((it, i) => (it.disabled ? -1 : i)).filter(i => i >= 0)
  if (e.key === 'Escape') {
    close()
    return
  }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    const cur = enabled.indexOf(active.value)
    const next = e.key === 'ArrowDown' ? (cur + 1) % enabled.length : (cur - 1 + enabled.length) % enabled.length
    active.value = enabled[next] ?? -1
  }
  else if (e.key === 'Enter' && active.value >= 0) {
    e.preventDefault()
    choose(props.items[active.value]!)
  }
}

async function toggle() {
  if (open.value)
    return close()
  place()
  open.value = true
  active.value = -1
  await nextTick()
  document.addEventListener('pointerdown', onDocDown)
  window.addEventListener('keydown', onKey)
  window.addEventListener('resize', close)
  window.addEventListener('scroll', close, true)
}
function close() {
  open.value = false
  document.removeEventListener('pointerdown', onDocDown)
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('resize', close)
  window.removeEventListener('scroll', close, true)
}
function choose(item: MenuItem) {
  if (item.disabled)
    return
  emit('select', item.key)
  if (item.checked === undefined)
    close()
}
onBeforeUnmount(close)
</script>

<template>
  <span ref="trigger" class="u-menu-trigger" @click.stop>
    <slot name="trigger" :open="open" :toggle="toggle" />
  </span>
  <Teleport to="body">
    <div
      v-if="open" ref="panel" class="u-menu" role="menu"
      :style="{
        top: pos.up ? undefined : `${pos.top}px`,
        bottom: pos.up ? `${pos.bottom}px` : undefined,
        left: align === 'start' ? `${pos.left}px` : undefined,
        right: align === 'end' ? `${pos.right}px` : undefined,
      }"
    >
      <template v-for="(it, i) in items" :key="it.key">
        <hr v-if="it.divider" class="u-menu__div">
        <button
          type="button" role="menuitem" class="u-menu__item"
          :class="{ 'is-danger': it.danger, 'is-active': active === i }" :disabled="it.disabled"
          @mouseenter="active = i" @click="choose(it)"
        >
          <span class="u-menu__icon">
            <Check v-if="it.checked" :size="14" />
            <component :is="it.icon" v-else-if="it.icon" :size="14" />
          </span>
          <span class="u-menu__label">{{ it.label }}</span>
        </button>
      </template>
    </div>
  </Teleport>
</template>

<style scoped>
.u-menu-trigger { display: inline-flex; }
.u-menu {
  position: fixed; z-index: var(--z-overlay); width: max-content; min-width: 120px; max-width: 320px; max-height: min(420px, 70vh); overflow: auto; padding: 4px;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2);
}
.u-menu__item {
  display: flex; align-items: center; gap: 8px; width: 100%; height: 30px; padding: 0 12px 0 8px;
  border: 0; border-radius: var(--radius-sm); background: none; color: var(--text); text-align: left; cursor: pointer; font-size: var(--text-md);
}
.u-menu__item.is-active, .u-menu__item:hover:not(:disabled) { background: var(--surface-hover); }
.u-menu__item.is-danger { color: var(--danger); }
.u-menu__item:disabled { opacity: 0.45; cursor: not-allowed; }
.u-menu__label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.u-menu__icon { flex: none; width: 14px; display: inline-grid; place-items: center; color: var(--text-3); }
.is-danger .u-menu__icon { color: inherit; }
.u-menu__div { margin: 4px 0; border: 0; border-top: 1px solid var(--line); }
</style>
