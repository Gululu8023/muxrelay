/** 浏览器拒绝剪贴板写入时直接报告失败，仅在缺少 writeText 时兼容 HTTP 页面。 */
export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    const clipboard = navigator.clipboard
    if (typeof clipboard?.writeText === 'function') {
      await clipboard.writeText(text)
      return true
    }

    // 只在同步复制命令期间接管 copy 事件，避免将明文放入 DOM 或交给其他复制处理器。
    let written = false
    function onCopy(event: ClipboardEvent) {
      event.preventDefault()
      event.stopImmediatePropagation()
      if (!event.clipboardData) return
      try {
        event.clipboardData.setData('text/plain', text)
        written = true
      } catch {
        // 事件回调的异常不会传回 execCommand。
        written = false
      }
    }
    document.addEventListener('copy', onCopy, { capture: true, once: true })
    try {
      return document.execCommand('copy') && written
    } finally {
      document.removeEventListener('copy', onCopy, true)
    }
  } catch {
    return false
  }
}
