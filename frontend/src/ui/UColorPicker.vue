<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { Pipette } from '@lucide/vue'
import { floatingLeft } from './floating'
import UIconButton from './UIconButton.vue'
import UInput from './UInput.vue'
import { t } from '@/i18n'

/**
 * 取色浮层：默认插槽是触发器（插槽参数 open），点击切换；面板 Teleport 到 body 并 fixed 定位。
 * anchor 指定定位基准（如整排预设色块），面板在其下方左对齐，放不下时右对齐；缺省以触发器为基准。
 * 点击外部、按 Esc、外部容器滚动或窗口缩放时关闭；Esc 在捕获阶段独占，不会连带关闭所在弹窗。
 * 展开状态属于组件自身，所在弹窗关闭卸载后自然复位。改动实时写回模型，提交由所在表单负责，不另设确认。
 * 值固定为大写 8 位 #RRGGBBAA（含透明度），与分组颜色的存储合同一致。
 *  - 饱和度/明度方块、色相滑条、透明度滑条（右侧显示百分比）联动；方向键微调，Shift 加大步长
 *  - 色值输入接受 6/8 位 HEX（可省略 #）或 rgb()/rgba()；未带透明度时保留当前透明度；非法输入提示错误，不写回模型
 *  - 吸管只在浏览器提供 EyeDropper 时显示
 * 内部以 HSV 为准：饱和度或明度为 0 时无法从 RGB 还原色相，拖到黑白边缘再拖回时色相不跳变。
 */
const props = defineProps<{ anchor?: HTMLElement | null }>()
const model = defineModel<string>({ required: true })

interface Rgb { r: number, g: number, b: number }
type Parsed = Rgb & { a: number | null }
const HEX = /^#?([0-9a-f]{6})([0-9a-f]{2})?$/i
const RGBA = /^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*(?:,\s*(\d*\.?\d+%?)\s*)?\)$/i
const clamp = (value: number, min = 0, max = 1) => Math.min(max, Math.max(min, value))
const hex2 = (value: number) => Math.round(value).toString(16).padStart(2, '0').toUpperCase()

function parse(value: string): Parsed | null {
  const text = value.trim()
  const hex = HEX.exec(text)
  if (hex) {
    const n = Number.parseInt(hex[1]!, 16)
    return { r: n >> 16 & 255, g: n >> 8 & 255, b: n & 255, a: hex[2] ? Number.parseInt(hex[2], 16) / 255 : null }
  }
  const rgba = RGBA.exec(text)
  if (!rgba) return null
  const [r, g, b] = [rgba[1], rgba[2], rgba[3]].map(Number) as [number, number, number]
  if (r > 255 || g > 255 || b > 255) return null
  const raw = rgba[4]
  const a = raw === undefined ? null : raw.endsWith('%') ? Number(raw.slice(0, -1)) / 100 : Number(raw)
  return a === null || (a >= 0 && a <= 1) ? { r, g, b, a } : null
}
function rgbToHsv({ r, g, b }: Rgb) {
  const [rr, gg, bb] = [r / 255, g / 255, b / 255]
  const max = Math.max(rr, gg, bb), d = max - Math.min(rr, gg, bb)
  const h = d === 0 ? 0 : max === rr ? ((gg - bb) / d + 6) % 6 : max === gg ? (bb - rr) / d + 2 : (rr - gg) / d + 4
  return { h: h * 60, s: max === 0 ? 0 : d / max, v: max }
}
function hsvToRgb({ h, s, v }: { h: number, s: number, v: number }): Rgb {
  const f = (n: number) => { const k = (n + h / 60) % 6; return (v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255 }
  return { r: f(5), g: f(3), b: f(1) }
}

const hsv = ref({ h: 0, s: 0, v: 0 }), alpha = ref(1)
const rgb = computed(() => hsvToRgb(hsv.value))
const rgbHex = computed(() => '#' + hex2(rgb.value.r) + hex2(rgb.value.g) + hex2(rgb.value.b))
const value = computed(() => rgbHex.value + hex2(alpha.value * 255))
const percent = computed(() => Math.round(alpha.value * 100))
const draft = ref('')
const draftInvalid = computed(() => !parse(draft.value))

function load(next: Rgb, a: number) {
  const target = rgbToHsv(next)
  // 灰阶没有色相：沿用当前色相，避免滑块跳回红色
  if (target.s === 0 || target.v === 0) target.h = hsv.value.h
  hsv.value = target; alpha.value = a
}
function syncDraft() { draft.value = rgbHex.value }
function commit() { model.value = value.value; syncDraft() }

watch(model, next => {
  if (next.toUpperCase() === value.value) return
  const color = parse(next)
  if (!color) return
  load(color, color.a ?? 1); syncDraft()
}, { immediate: true })
// 初始值恰好等于内部默认色时上面的同步会跳过，这里补齐输入框
syncDraft()

// 输入只在可解析且与当前色不同时写回；输入框保留用户原文，失焦后再规范为 HEX
watch(draft, text => {
  const color = parse(text)
  if (!color) return
  const nextAlpha = color.a ?? alpha.value
  const current = rgb.value
  if ([color.r - current.r, color.g - current.g, color.b - current.b].every(d => Math.abs(d) < 0.5) && Math.round(nextAlpha * 255) === Math.round(alpha.value * 255)) return
  load(color, nextAlpha)
  model.value = value.value
})

const area = ref<HTMLElement | null>(null)
let dragging = false
function pick(event: PointerEvent) {
  const rect = area.value!.getBoundingClientRect()
  hsv.value = { ...hsv.value, s: clamp((event.clientX - rect.left) / rect.width), v: 1 - clamp((event.clientY - rect.top) / rect.height) }
  commit()
}
// 指针捕获让拖出方块后仍持续取色，直到松开
function startPick(event: PointerEvent) {
  dragging = true
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
  pick(event)
}
function movePick(event: PointerEvent) { if (dragging) pick(event) }
function stopPick() { dragging = false }
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }
function areaKey(event: KeyboardEvent) {
  const direction = ARROWS[event.key]
  if (!direction) return
  event.preventDefault()
  const step = event.shiftKey ? 0.05 : 0.01
  hsv.value = { ...hsv.value, s: clamp(hsv.value.s + direction[0] * step), v: clamp(hsv.value.v + direction[1] * step) }
  commit()
}
function setHue(event: Event) { hsv.value = { ...hsv.value, h: Number((event.target as HTMLInputElement).value) }; commit() }
function setAlpha(event: Event) { alpha.value = Number((event.target as HTMLInputElement).value) / 100; commit() }
// 原生滑条处理单步方向键；Shift 时改为大步长（色相 10°、透明度 10%）
function rangeKey(event: KeyboardEvent, kind: 'hue' | 'alpha') {
  const direction = ARROWS[event.key]
  if (!event.shiftKey || !direction) return
  event.preventDefault()
  const delta = direction[0] + direction[1]
  if (kind === 'hue') hsv.value = { ...hsv.value, h: clamp(hsv.value.h + delta * 10, 0, 359) }
  else alpha.value = clamp(alpha.value + delta * 0.1)
  commit()
}

const open = ref(false), trigger = ref<HTMLElement | null>(null), panel = ref<HTMLElement | null>(null), pos = ref({ top: 0, left: 0 })
async function show() {
  open.value = true
  await nextTick()
  position()
  document.addEventListener('mousedown', onOutside, true)
  window.addEventListener('keydown', onEscape, true)
  window.addEventListener('scroll', onScroll, true)
  window.addEventListener('resize', hide)
}
function hide() {
  open.value = false; dragging = false; syncDraft()
  document.removeEventListener('mousedown', onOutside, true)
  window.removeEventListener('keydown', onEscape, true)
  window.removeEventListener('scroll', onScroll, true)
  window.removeEventListener('resize', hide)
}
function toggle() { if (open.value) hide(); else void show() }
function position() {
  const base = props.anchor ?? trigger.value, p = panel.value?.getBoundingClientRect()
  if (!base || !p) return
  const b = base.getBoundingClientRect()
  const top = b.bottom + 6 + p.height > window.innerHeight ? Math.max(8, b.top - 6 - p.height) : b.bottom + 6
  pos.value = { top, left: floatingLeft(base, p.width) }
}
function onOutside(event: MouseEvent) {
  const node = event.target as Node
  if (!panel.value?.contains(node) && !trigger.value?.contains(node)) hide()
}
function onEscape(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  event.stopImmediatePropagation()
  hide()
}
/** 面板自身滚动不关闭，其他容器滚动才关闭（避免错位） */
function onScroll(event: Event) { if (!panel.value?.contains(event.target as Node)) hide() }
onBeforeUnmount(hide)

type EyeDropperApi = new () => { open: () => Promise<{ sRGBHex: string }> }
const EyeDropper = (window as unknown as { EyeDropper?: EyeDropperApi }).EyeDropper
async function eyedrop() {
  try {
    const color = parse((await new EyeDropper!().open()).sRGBHex)
    if (color) { load(color, alpha.value); commit() }
  }
  catch (cause) {
    // 用户按 Esc 取消取色时浏览器以 AbortError 拒绝，属于正常结束
    if (!(cause instanceof DOMException && cause.name === 'AbortError')) throw cause
  }
}
</script>

<template>
  <span ref="trigger" class="ucp-trigger" @click="toggle"><slot :open="open" /></span>
  <Teleport to="body">
    <div v-if="open" ref="panel" class="ucp" role="dialog" :aria-label="t('console.colorPicker.title')" :style="{ top: `${pos.top}px`, left: `${pos.left}px`, '--hue': `hsl(${hsv.h} 100% 50%)`, '--rgb': rgbHex, '--rgba': value }">
      <div
        ref="area" class="ucp__area" tabindex="0" role="slider" :aria-label="t('console.colorPicker.area')"
        :aria-valuenow="Math.round(hsv.s * 100)" :aria-valuetext="`${Math.round(hsv.s * 100)}% / ${Math.round(hsv.v * 100)}%`"
        @pointerdown="startPick" @pointermove="movePick" @pointerup="stopPick" @pointercancel="stopPick" @keydown="areaKey"
      >
        <i class="ucp__thumb" :style="{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%` }" />
      </div>
      <div class="ucp__row">
        <span class="ucp__preview" aria-hidden="true" />
        <div class="ucp__sliders">
          <input class="ucp__range ucp__range--hue" type="range" min="0" max="359" :value="Math.round(hsv.h)" :aria-label="t('console.colorPicker.hue')" @input="setHue" @keydown="rangeKey($event, 'hue')">
          <span />
          <input class="ucp__range ucp__range--alpha" type="range" min="0" max="100" :value="percent" :aria-label="t('console.colorPicker.alpha')" :aria-valuetext="`${percent}%`" @input="setAlpha" @keydown="rangeKey($event, 'alpha')">
          <span class="ucp__pct mono">{{ percent }}%</span>
        </div>
      </div>
      <div class="ucp__row">
        <UInput v-model="draft" class="ucp__input" :class="{ 'is-invalid': draftInvalid }" :aria-label="t('console.colorPicker.hex')" :aria-invalid="draftInvalid" :placeholder="t('console.colorPicker.placeholder')" mono @blur="syncDraft" />
        <UIconButton v-if="EyeDropper" :label="t('console.colorPicker.eyedropper')" @click="eyedrop"><Pipette :size="15" /></UIconButton>
      </div>
      <p v-if="draftInvalid" class="ucp__error" role="alert">{{ t('console.colorPicker.invalidHex') }}</p>
    </div>
  </Teleport>
</template>

<style scoped>
.ucp-trigger { display: inline-flex; }
.ucp { --checker: conic-gradient(#d4d7de 25%, #fff 0 50%, #d4d7de 0 75%, #fff 0) 0 0 / 8px 8px;
  position: fixed; z-index: var(--z-overlay); width: 272px; display: grid; gap: var(--space-3); padding: var(--space-3);
  border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); box-shadow: var(--shadow-2); }
.ucp__area { position: relative; height: 136px; border-radius: var(--radius-sm); cursor: crosshair; touch-action: none;
  background: linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, transparent), var(--hue); }
.ucp__area:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.ucp__thumb { position: absolute; width: 14px; height: 14px; border: 2px solid #fff; border-radius: 50%; transform: translate(-50%, -50%); background: var(--rgb);
  box-shadow: 0 0 0 1px rgb(0 0 0 / 30%), 0 1px 3px rgb(0 0 0 / 30%); pointer-events: none; }
.ucp__row { display: flex; align-items: center; gap: var(--space-2); min-width: 0; }
/* 预览与透明度条叠在棋盘格上，半透明色可辨 */
.ucp__preview { flex: none; width: 32px; height: 32px; border-radius: var(--radius-sm); background: linear-gradient(var(--rgba), var(--rgba)), var(--checker); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 10%); }
/* 两根滑条同宽；透明度百分比放在第二列，色相行第二列留空保持对齐 */
.ucp__sliders { flex: 1; display: grid; grid-template-columns: minmax(0, 1fr) 36px; align-items: center; gap: 10px 8px; min-width: 0; }
.ucp__pct { font-size: var(--text-xs); color: var(--text-2); text-align: right; }
.ucp__range { width: 100%; height: 10px; margin: 0; border-radius: var(--radius-pill); appearance: none; cursor: pointer; }
.ucp__range--hue { background: linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00); }
.ucp__range--alpha { background: linear-gradient(to right, transparent, var(--rgb)), var(--checker); }
.ucp__range:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.ucp__range::-webkit-slider-thumb { width: 14px; height: 14px; border: 2px solid #fff; border-radius: 50%; background: transparent; box-shadow: 0 0 0 1px rgb(0 0 0 / 30%), 0 1px 3px rgb(0 0 0 / 30%); appearance: none; }
.ucp__range::-moz-range-thumb { width: 10px; height: 10px; border: 2px solid #fff; border-radius: 50%; background: transparent; box-shadow: 0 0 0 1px rgb(0 0 0 / 30%), 0 1px 3px rgb(0 0 0 / 30%); }
/* UInput 根节点不一定带本组件的作用域属性，用 :deep 保证输入框可收缩，不把面板撑宽 */
.ucp__row :deep(.ucp__input) { flex: 1; min-width: 0; }
.ucp__row :deep(.ucp__input input) { width: 0; }
.ucp__row :deep(.ucp__input.is-invalid) { border-color: var(--danger); }
.ucp__error { margin: calc(var(--space-2) * -1) 0 0; font-size: var(--text-xs); color: var(--danger); }
</style>
