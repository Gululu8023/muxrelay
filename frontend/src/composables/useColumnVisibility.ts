import { computed, ref, watch } from 'vue'
import type { TableColumn } from '@/ui'

/**
 * 列显示状态（全站列表统一）：按列的书写顺序显示，可隐藏任意列，locked 的列固定显示。
 * 选择保存在本地（storageKey），刷新后保留；reset 回到默认显示集合。
 * actions 列（行操作）不出现在列设置里，始终显示。
 */
export function useColumnVisibility(storageKey: string, all: () => TableColumn[], defaults: string[], locked: string[] = []) {
  const key = `muxrelay-console-cols:${storageKey}`
  const read = () => {
    try {
      const v = JSON.parse(localStorage.getItem(key) ?? 'null') as string[] | null
      return Array.isArray(v) ? v : null
    }
    catch {
      return null
    }
  }
  const shown = ref(new Set<string>(read() ?? defaults))
  watch(shown, v => localStorage.setItem(key, JSON.stringify([...v])))

  const columns = computed(() => all().filter(c => c.key === 'actions' || locked.includes(c.key) || shown.value.has(c.key)))
  const options = computed(() => all().filter(c => c.key !== 'actions').map(c => ({ key: c.key, label: c.label || c.key, checked: locked.includes(c.key) || shown.value.has(c.key), locked: locked.includes(c.key) })))
  function toggle(k: string) {
    if (locked.includes(k))
      return
    const next = new Set(shown.value)
    if (!next.delete(k))
      next.add(k)
    shown.value = next
  }
  function reset() {
    shown.value = new Set(defaults)
  }
  return { columns, options, toggle, reset }
}
