/**
 * 浮层滚动条：全站统一隐藏原生滚动条（样式见 styles/base.css），滚动条画在 body 下的两个固定定位元素里，
 * 浮于内容之上，出现与消失都不占布局宽高，纵向与横向各一个。
 *  - 鼠标悬停在可滚动区域时，显示离指针最近的纵向与横向可滚动祖先的滚动条
 *  - 滚动、拖动时保持显示，停止后若指针不在其上则淡出
 *  - 不包装任何滚动容器，表头吸顶、横向滚动等原有行为不变；键盘与滚轮仍走原生滚动
 * 只处理鼠标；触屏设备由系统自己的浮层滚动条负责。
 */
type Axis = 'x' | 'y'
interface Bar { track: HTMLElement, thumb: HTMLElement, target: HTMLElement | null }

const INSET = 2
const SIZE = 10
const MIN_THUMB = 28

function make(axis: Axis): Bar {
  const track = document.createElement('div')
  const thumb = document.createElement('div')
  track.className = `os-track os-track--${axis}`
  thumb.className = 'os-thumb'
  track.appendChild(thumb)
  return { track, thumb, target: null }
}
const bars: Record<Axis, Bar> = { y: make('y'), x: make('x') }
let flashTimer = 0
let raf = 0

function scrollable(el: HTMLElement, axis: Axis) {
  const cs = getComputedStyle(el)
  const o = axis === 'y' ? cs.overflowY : cs.overflowX
  if (o !== 'auto' && o !== 'scroll')
    return false
  return axis === 'y' ? el.scrollHeight - el.clientHeight > 1 : el.scrollWidth - el.clientWidth > 1
}
function find(start: EventTarget | null, axis: Axis) {
  // SVG 等非 HTML 元素也要能向上找到可滚动祖先
  for (let el = start instanceof Element ? (start as HTMLElement) : null; el && el !== document.body; el = el.parentElement) {
    if (scrollable(el, axis))
      return el
  }
  return null
}

/** 按目标当前的几何与滚动位置摆放滚动条；目标已不可滚动时隐藏 */
function place(axis: Axis) {
  const b = bars[axis]
  const el = b.target
  if (!el || !el.isConnected || !scrollable(el, axis)) {
    b.target = null
    b.track.classList.remove('is-on')
    return
  }
  const r = el.getBoundingClientRect()
  const left = r.left + el.clientLeft
  const top = r.top + el.clientTop
  const other = bars[axis === 'y' ? 'x' : 'y'].target === el ? SIZE : 0
  if (axis === 'y') {
    const len = el.clientHeight - INSET * 2 - other
    const thumb = Math.max(MIN_THUMB, (len * el.clientHeight) / el.scrollHeight)
    const range = el.scrollHeight - el.clientHeight
    Object.assign(b.track.style, { left: `${left + el.clientWidth - SIZE - INSET}px`, top: `${top + INSET}px`, height: `${len}px`, width: `${SIZE}px` })
    b.thumb.style.height = `${thumb}px`
    b.thumb.style.transform = `translateY(${range ? (el.scrollTop / range) * (len - thumb) : 0}px)`
  }
  else {
    const len = el.clientWidth - INSET * 2 - other
    const thumb = Math.max(MIN_THUMB, (len * el.clientWidth) / el.scrollWidth)
    const range = el.scrollWidth - el.clientWidth
    Object.assign(b.track.style, { left: `${left + INSET}px`, top: `${top + el.clientHeight - SIZE - INSET}px`, width: `${len}px`, height: `${SIZE}px` })
    b.thumb.style.width = `${thumb}px`
    b.thumb.style.transform = `translateX(${range ? (el.scrollLeft / range) * (len - thumb) : 0}px)`
  }
  b.track.classList.add('is-on')
}
const placeAll = () => { place('y'); place('x') }
const schedule = () => { raf ||= requestAnimationFrame(() => { raf = 0; placeAll() }) }

let hoverY: HTMLElement | null = null
let hoverX: HTMLElement | null = null
let dragging = false
function show(y: HTMLElement | null, x: HTMLElement | null) {
  bars.y.target = y
  bars.x.target = x
  placeAll()
}

export function installOverlayScroll() {
  document.body.append(bars.y.track, bars.x.track)
  const insideBar = (t: EventTarget | null) => t instanceof Node && (bars.y.track.contains(t) || bars.x.track.contains(t))

  document.addEventListener('pointerover', (e) => {
    if (e.pointerType !== 'mouse' || dragging || insideBar(e.target))
      return
    hoverY = find(e.target, 'y')
    hoverX = find(e.target, 'x')
    show(hoverY, hoverX)
  }, true)
  document.documentElement.addEventListener('pointerleave', () => {
    if (!dragging) {
      hoverY = hoverX = null
      show(null, null)
    }
  })
  document.addEventListener('pointermove', (e) => {
    if (e.pointerType === 'mouse' && !dragging && (bars.y.target || bars.x.target))
      schedule()
  }, true)
  window.addEventListener('resize', schedule)

  // 滚动时（含键盘、程序触发）保持显示，停止后回到悬停状态
  document.addEventListener('scroll', (e) => {
    const t = e.target instanceof HTMLElement ? e.target : null
    if (t && !dragging) {
      if (scrollable(t, 'y'))
        bars.y.target = t
      if (scrollable(t, 'x'))
        bars.x.target = t
    }
    schedule()
    clearTimeout(flashTimer)
    flashTimer = window.setTimeout(() => { if (!dragging) show(hoverY, hoverX) }, 900)
  }, true)

  for (const axis of ['y', 'x'] as const) {
    const { track, thumb } = bars[axis]
    const prop = axis === 'y' ? 'scrollTop' : 'scrollLeft'
    track.addEventListener('pointerdown', (e) => {
      const el = bars[axis].target
      if (!el)
        return
      e.preventDefault()
      const tr = track.getBoundingClientRect()
      const th = thumb.getBoundingClientRect()
      const pos = axis === 'y' ? e.clientY : e.clientX
      if (e.target !== thumb) {
        // 点击轨道：按页翻动
        const page = axis === 'y' ? el.clientHeight : el.clientWidth
        el[prop] += (pos < (axis === 'y' ? th.top : th.left) ? -1 : 1) * page * 0.9
        return
      }
      dragging = true
      const from = el[prop]
      const len = axis === 'y' ? tr.height - th.height : tr.width - th.width
      const range = axis === 'y' ? el.scrollHeight - el.clientHeight : el.scrollWidth - el.clientWidth
      thumb.setPointerCapture(e.pointerId)
      track.classList.add('is-drag')
      const move = (ev: PointerEvent) => { el[prop] = from + (((axis === 'y' ? ev.clientY : ev.clientX) - pos) / (len || 1)) * range }
      const up = () => {
        dragging = false
        track.classList.remove('is-drag')
        thumb.removeEventListener('pointermove', move)
        thumb.removeEventListener('pointerup', up)
        thumb.removeEventListener('pointercancel', up)
      }
      thumb.addEventListener('pointermove', move)
      thumb.addEventListener('pointerup', up)
      thumb.addEventListener('pointercancel', up)
    })
  }
}
