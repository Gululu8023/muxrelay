import { onScopeDispose, ref, watch } from 'vue'
import type { Ref } from 'vue'

/** 表单文本即时更新；只延后服务端搜索，清空与 Enter 立即提交。 */
export function useDebouncedSearch(input: Ref<string>, delay = 300) {
  const query = ref(input.value)
  let timer: ReturnType<typeof setTimeout> | undefined
  function submit(event?: KeyboardEvent) {
    // 输入法确认用的 Enter 仍在组合输入中，交给原生 v-model 完成后再搜索。
    if (event?.isComposing) return
    clearTimeout(timer); query.value = input.value
  }
  watch(input, value => { clearTimeout(timer); if (!value.trim()) submit(); else timer = setTimeout(submit, delay) })
  onScopeDispose(() => clearTimeout(timer))
  return { query, submit }
}
