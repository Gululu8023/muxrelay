import { onMounted } from 'vue'
import type { Ref } from 'vue'
import { useRoute } from 'vue-router'

/** 深链：?expand=<id> 打开页面时展开指定行，first 表示当前列表的第一行。 */
export function useExpandDeepLink(expanded: Ref<Set<string>>, firstId: () => string | undefined) {
  const route = useRoute()
  onMounted(() => {
    const q = route.query.expand
    if (typeof q !== 'string')
      return
    const id = q === 'first' ? firstId() : q
    if (id)
      expanded.value = new Set([id])
  })
}
