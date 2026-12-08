import { inject, provide, ref, shallowRef, watch } from 'vue'
import type { InjectionKey, Ref, ShallowRef } from 'vue'

const cacheKey: InjectionKey<ReturnType<typeof createCache>> = Symbol('page-cache')
function createCache() {
  return { snapshots: new Map<string, unknown>(), state: new Map<string, Ref<unknown>>() }
}

/** 缓存属于当前外壳实例；身份 generation 变化会销毁外壳及所有快照。 */
export function providePageCache() { const cache = createCache(); provide(cacheKey, cache); return cache }
export function usePageCache() { return inject(cacheKey, undefined) }

/** 只保存浏览条件和已保存配置，不保存编辑草稿、凭据或提交中的操作。 */
export function usePageState<T>(key: string, initial: T): Ref<T> {
  const cache = usePageCache()
  if (!cache) return ref(initial) as Ref<T>
  if (!cache.state.has(key)) cache.state.set(key, ref(initial) as Ref<unknown>)
  return cache.state.get(key) as Ref<T>
}

/** 页面销毁期间也可能切换全局范围；返回时重置旧范围的页码。 */
export function usePageScope(key: string, scope: () => string, page: Ref<number>) {
  const previous = usePageState(key + '.scope', scope())
  // 后续变化沿用默认 pre 调度：父级先完成离页/切换分区的卸载，避免旧页面用目标路由重置缓存页码。
  // 首次执行仍同步核对范围，保证恢复快照和发起查询之前页码已经正确。
  watch(scope, value => { if (previous.value !== value) { previous.value = value; page.value = 1 } }, { immediate: true })
}

export function useSavedSnapshot<T>(key: string): ShallowRef<T | null> {
  const cache = usePageCache()
  const value = shallowRef<T | null>((cache?.snapshots.get(key) as T | undefined) ?? null)
  watch(value, next => { if (next !== null) cache?.snapshots.set(key, next) }, { flush: 'sync' })
  return value
}
