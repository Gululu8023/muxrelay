/**
 * 悬停提示：全站统一接管原生 title，替代浏览器自带的慢且样式不一的提示框。只适合一行左右的简单说明，
 * 需要排版的详情用 UPopover 等专用弹层。
 *  - 鼠标悬停到带 title 的元素（含组件透传到根元素的 title）后短暂延迟显示；刚从另一个提示移过来时立即显示
 *  - 显示期间临时移除元素的 title 以屏蔽原生提示，指针离开后还原；按下、滚动只隐藏，仍在元素上时不还原，
 *    免得原生提示又冒出来。元素与组件的 title 写法不变
 *  - 显示期间 title 被重新渲染时同步新文本并再次移除，避免原生提示冒出来，还原时用最新值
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
// Vue 在悬停期间重新写入 title 时接住新值，再次移除
const watcher = new MutationObserver(() => {
  const next = host?.getAttribute('title')
  if (!host || next == null)
    return
  text = next
  host.removeAttribute('title')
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
  if (host && !host.hasAttribute('title'))
    host.setAttribute('title', text)
  host = null
}

export function installHoverTip() {
  document.body.append(tip)

  document.addEventListener('pointerover', (e) => {
    if (e.pointerType !== 'mouse')
      return
    const el = e.target instanceof Element ? e.target.closest('[title]') : null
    // 仍在当前元素内部移动时不切换；当前元素的 title 已摘掉，closest 只会找到内层另带 title 的子元素（切换过去）或外层祖先（忽略）
    if (host && e.target instanceof Node && host.contains(e.target) && !(el && host.contains(el)))
      return
    release()
    if (!el)
      return
    host = el
    text = el.getAttribute('title') ?? ''
    el.removeAttribute('title')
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
