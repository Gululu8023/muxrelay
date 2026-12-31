import { onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'

/**
 * 多段文字各自限行、各自展开。元素用 data-index 标明序号，限行由各组件的样式完成，未超出时不显示展开按钮。
 * key 变化表示换了一套内容，全部恢复收起；content 变化时重新测量。两组文字需要一起展开时，传入同一个 opened。
 */
export function useClamp(els: Ref<HTMLElement[]>, key: () => string, content: () => string = key, opened = ref<number[]>([])) {
  const long = ref<number[]>([])
  const toggle = (index: number) => { opened.value = opened.value.includes(index) ? opened.value.filter(x => x !== index) : [...opened.value, index] }
  function measure() {
    // 已展开的文字量不出是否超长，沿用收起时的结果
    const next = els.value.map(el => ({ index: Number(el.dataset.index), over: el.scrollHeight > el.clientHeight + 1 }))
      .filter(x => opened.value.includes(x.index) ? long.value.includes(x.index) : x.over).map(x => x.index)
    if (next.join() !== long.value.join()) long.value = next
  }
  const watcher = new ResizeObserver(measure)
  function observe() { watcher.disconnect(); els.value.forEach(el => watcher.observe(el)); measure() }
  watch(key, () => { opened.value = [] })
  watch([content, opened], observe, { flush: 'post' })
  onMounted(observe)
  onBeforeUnmount(() => watcher.disconnect())
  return { opened, long, toggle }
}
