import { computed, ref, watch } from 'vue'
import type { Ref, WatchSource } from 'vue'

/**
 * 前端分页。正式工程是服务端分页（page、pageSize、total），接口形状一致，
 * 页面代码只依赖这里返回的 page / pageSize / total / rows。
 * resetOn 里的筛选条件变化时回到第一页；数据变化只做页码越界修正，避免操作后跳页。
 */
export function usePagination<T>(source: Ref<T[]>, resetOn: WatchSource[] = [], initialSize = 20) {
  const page = ref(1)
  const pageSize = ref(initialSize)
  const total = computed(() => source.value.length)
  const rows = computed(() => source.value.slice((page.value - 1) * pageSize.value, page.value * pageSize.value))

  watch(resetOn, () => { page.value = 1 })
  watch(total, (n) => {
    const max = Math.max(1, Math.ceil(n / pageSize.value))
    if (page.value > max)
      page.value = max
  })
  return { page, pageSize, total, rows }
}
