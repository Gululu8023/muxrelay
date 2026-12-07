import { computed, ref } from 'vue'
import type { Ref } from 'vue'

/** 表格多选：选中集合以 id 保存，不随分页或筛选重建。 */
export function useSelection(visibleIds: Ref<string[]>) {
  const selected = ref(new Set<string>())
  const count = computed(() => selected.value.size)
  const allVisible = computed(() => visibleIds.value.length > 0 && visibleIds.value.every(id => selected.value.has(id)))
  const someVisible = computed(() => visibleIds.value.some(id => selected.value.has(id)))

  function toggle(id: string) {
    const next = new Set(selected.value)
    if (!next.delete(id))
      next.add(id)
    selected.value = next
  }
  function toggleAllVisible() {
    const next = new Set(selected.value)
    if (allVisible.value)
      visibleIds.value.forEach(id => next.delete(id))
    else
      visibleIds.value.forEach(id => next.add(id))
    selected.value = next
  }
  function clear() {
    selected.value = new Set()
  }
  return { selected, count, allVisible, someVisible, toggle, toggleAllVisible, clear }
}
