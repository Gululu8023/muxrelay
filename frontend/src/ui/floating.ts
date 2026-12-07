const EDGE = 8

/**
 * 以触发器左侧为基准的浮层（下拉、悬浮详情）的水平位置。
 * 默认与触发器左对齐；放不下时改为与触发器右对齐，向左展开；最后限制在边界内。
 * 浮层 Teleport 到 body，不会被弹窗裁切，但视觉上不应越出所在弹窗，所以边界取触发器所在弹窗，
 * 不在弹窗内时取视口，两侧各留 8px。
 */
export function floatingLeft(trigger: HTMLElement, width: number): number {
  const t = trigger.getBoundingClientRect()
  const box = trigger.closest('[role="dialog"]')?.getBoundingClientRect()
  const min = (box?.left ?? 0) + EDGE
  const max = Math.min(window.innerWidth, box?.right ?? Infinity) - EDGE
  const left = t.left + width <= max ? t.left : t.right - width
  return Math.max(min, Math.min(left, max - width))
}
