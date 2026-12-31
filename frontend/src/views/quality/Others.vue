<script setup lang="ts">
import { ref, watch } from 'vue'
import { ChevronDown, LoaderCircle, Square } from '@lucide/vue'
import type { Run } from '@/api/modules/quality'
import { t } from '@/i18n'
import { UButton } from '@/ui'
import { floatingLeft } from '@/ui/floating'
import type { Bench } from './useBench'

/** 当前未显示的进行中检测，可在此查看或停止。正在查看的检测由结果卡片头部显示进度和停止按钮。 */
const props = defineProps<{ bench: Bench, batches: Bench['batches'] }>()
const emit = defineEmits<{ focus: [run: Run] }>()
const trigger = ref<HTMLElement>(), panel = ref<HTMLElement>(), open = ref(false)
const pos = ref({ left: 0, top: 0, maxHeight: 330 })
function close(restore = true) {
  open.value = false
  if (restore) trigger.value?.querySelector('button')?.focus({ preventScroll: true })
}
function visit(run: Run) { close(); emit('focus', run) }
function stop(run: Run) { close(); void props.bench.stop(run) }
function tab(event: KeyboardEvent) {
  const controls = panel.value?.querySelectorAll('button:enabled')
  if (controls?.length && event.target === controls[event.shiftKey ? 0 : controls.length - 1]) {
    event.preventDefault()
    close()
  }
}

// 面板脱离结果卡片，按触发器在视口中的位置选择上下方向。面板自身滚动不关闭。
watch(panel, (element, _, cleanup) => {
  const anchor = trigger.value
  if (!element || !anchor) return
  const place = () => {
    const rect = anchor.getBoundingClientRect()
    if (rect.bottom <= 0 || rect.top >= window.innerHeight) return close(false)
    const below = window.innerHeight - rect.bottom - 14, above = rect.top - 14
    const height = Math.min(element.scrollHeight + 2, 330)
    const up = below < height && above > below
    const maxHeight = Math.min(330, Math.max(0, up ? above : below))
    const top = up ? rect.top - 6 - Math.min(height, maxHeight) : rect.bottom + 6
    pos.value = { left: floatingLeft(anchor, element.offsetWidth), top, maxHeight }
  }
  const outside = (event: Event) => {
    if (event.target instanceof Node && !element.contains(event.target) && !anchor.contains(event.target)) close(false)
  }
  const scroll = (event: Event) => {
    if (!(event.target instanceof Node && element.contains(event.target))) place()
  }
  place()
  element.querySelector('button')?.focus({ preventScroll: true })
  const resize = new ResizeObserver(place)
  resize.observe(anchor)
  resize.observe(element)
  document.addEventListener('pointerdown', outside)
  document.addEventListener('focusin', outside)
  window.addEventListener('resize', place)
  window.addEventListener('scroll', scroll, true)
  cleanup(() => {
    resize.disconnect()
    document.removeEventListener('pointerdown', outside)
    document.removeEventListener('focusin', outside)
    window.removeEventListener('resize', place)
    window.removeEventListener('scroll', scroll, true)
  })
}, { flush: 'post' })
// 轮询可能移除当前聚焦的批次，剩余批次仍应能通过键盘操作。
watch(() => props.batches.length, () => {
  if (document.activeElement === document.body) panel.value?.querySelector('button')?.focus()
}, { flush: 'post' })
</script>

<template>
  <div ref="trigger" class="qo" @keydown.esc.stop.prevent="close()">
    <UButton aria-haspopup="dialog" :aria-expanded="open" @click="open = !open" @keydown.down.prevent="open = true"><LoaderCircle :size="14" class="is-spin" />{{ t('quality.otherChecks', { n: batches.length }) }}<ChevronDown :size="15" /></UButton>
  </div>
  <Teleport to="body">
    <div v-if="open" ref="panel" class="qo__panel" role="dialog" :aria-label="t('quality.otherChecks', { n: batches.length })"
      :style="{ top: pos.top + 'px', left: pos.left + 'px', maxHeight: pos.maxHeight + 'px' }" @keydown.tab="tab" @keydown.esc.stop.prevent="close()">
      <div v-for="x in batches" :key="x.id">
        <button type="button" class="qo__open" :title="t('quality.viewBatch') + ' · ' + x.label" @click="visit(x.run)">
          <span><b>{{ x.project }}</b><small>{{ x.number }}</small></span>
          <span>{{ x.model }}</span>
          <span><span>{{ x.account }}</span><small>{{ x.text }}</small></span>
        </button>
        <button type="button" class="qo__stop" :aria-label="t('quality.stop') + ' · ' + x.label" :disabled="bench.stopping.includes(x.id)" @click="stop(x.run)"><Square :size="11" />{{ t('quality.stopShort') }}</button>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.qo { display: inline-flex; }
.qo__panel { position: fixed; z-index: var(--z-overlay); width: min(340px, calc(100vw - 16px)); padding: 6px; border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); box-shadow: var(--shadow-2); overflow: auto; overscroll-behavior: contain; }
.qo__panel > div { display: flex; align-items: center; border-radius: var(--radius-sm); }
.qo__panel > div:hover, .qo__panel > div:focus-within { background: var(--surface-hover); }
.qo__panel button { border: 0; background: none; font: inherit; cursor: pointer; }
.qo__open { flex: 1; display: grid; gap: 3px; grid-template-columns: minmax(0, 1fr); min-width: 0; padding: 8px; color: var(--text); text-align: left; }
.qo__open > span:first-child, .qo__open > span:last-child { display: flex; align-items: center; gap: 6px; }
.qo__open b, .qo__open span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.qo__open small { margin-left: auto; flex: none; font-variant-numeric: tabular-nums; }
.qo__open small, .qo__open > span:not(:first-child) { color: var(--text-2); font-size: var(--text-sm); }
.qo__panel .qo__stop { display: flex; align-items: center; flex: none; gap: 6px; padding: 10px; color: var(--text-2); font-size: var(--text-sm); font-weight: 600; }
.qo__stop:hover:enabled { color: var(--danger); }
.qo__stop:disabled { opacity: .5; cursor: not-allowed; }
.is-spin { color: var(--accent-text); animation: spin 1.1s linear infinite; } @keyframes spin { to { transform: rotate(1turn); } } @media (prefers-reduced-motion: reduce) { .is-spin { animation: none; } }
</style>
