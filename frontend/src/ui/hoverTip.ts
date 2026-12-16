/**
 * 悬停提示：全站统一接管原生 title，替代浏览器自带的慢且样式不一的提示框。只适合一行左右的简单说明，
 * 需要排版的详情用 UPopover 等专用弹层。
 *  - 鼠标悬停到带 title 的元素（含组件透传到根元素的 title）后短暂延迟显示；刚从另一个提示移过来时立即显示
 *  - 显示期间临时清空元素的 title 以屏蔽原生提示，指针离开后还原；按下、滚动只隐藏，仍在元素上时不还原，
 *    免得原生提示又冒出来。元素与组件的 title 写法不变
 *  - 显示期间 title 被重新渲染时同步新文本；业务移除提示时立即关闭，离开后也不再还原旧值
 * 只处理鼠标；触屏没有悬停，保持原生行为。
 */
const DELAY = 350
const GAP = 6
const EDGE = 8

const tip = document.createElement('div')
tip.className = 'u-tip'
tip.setAttribute('role', 'tooltip')

let host: Element | null = null
let text = ''
let timer = 0
let lastHide = 0
// 保留空 title 占位，Vue 取消提示（如 1.1K 刷新为 980）时才能观察到属性删除。
const watcher = new MutationObserver(() => {
  if (!host)
    return
  text = host.getAttribute('title') ?? ''
  if (!text.trim()) {
    release()
    return
  }
  host.setAttribute('title', '')
  watcher.takeRecords() // 忽略本次占位写入
  if (tip.classList.contains('is-on')) {
    tip.textContent = text
    place()
  }
})

function place() {
  if (!host)
    return
  const r = host.getBoundingClientRect()
  const w = tip.offsetWidth
  const h = tip.offsetHeight
  const above = r.top - GAP - h >= EDGE
  tip.style.top = `${above ? r.top - GAP - h : r.bottom + GAP}px`
  tip.style.left = `${Math.max(EDGE, Math.min(r.left + r.width / 2 - w / 2, window.innerWidth - EDGE - w))}px`
}

function show() {
  if (!host?.isConnected || !text.trim())
    return
  tip.textContent = text
  tip.classList.add('is-on')
  place()
}

function hide() {
  clearTimeout(timer)
  if (tip.classList.contains('is-on')) {
    tip.classList.remove('is-on')
    lastHide = Date.now()
  }
}

function release() {
  hide()
  watcher.disconnect()
  if (host?.getAttribute('title') === '' && text)
    host.setAttribute('title', text)
  host = null
}

export function installHoverTip() {
  document.body.append(tip)

  document.addEventListener('pointerover', (e) => {
    if (e.pointerType !== 'mouse')
      return
    const el = e.target instanceof Element ? e.target.closest('[title]') : null
    // 空 title 仍可被 closest 找到，只有进入另带 title 的子元素才切换。
    if (el === host)
      return
    release()
    if (!el)
      return
    host = el
    text = el.getAttribute('title') ?? ''
    el.setAttribute('title', '')
    watcher.observe(el, { attributes: true, attributeFilter: ['title'] })
    timer = window.setTimeout(show, Date.now() - lastHide < DELAY ? 0 : DELAY)
  }, true)
  document.addEventListener('pointerout', (e) => {
    if (host && !(e.relatedTarget instanceof Node && host.contains(e.relatedTarget)))
      release()
  }, true)
  document.addEventListener('pointerdown', hide, true)
  document.addEventListener('scroll', hide, true)
  window.addEventListener('blur', release)
}
