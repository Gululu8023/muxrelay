import { computed, onActivated, onDeactivated, ref, shallowRef, watchEffect } from 'vue'
import { operationError } from '@/utils/errors'
import { usePageCache } from './usePageCache'

/** key 标识资源，勿把同资源的刷新锚点加入 key；load 的同步段收集查询依赖。 */
export function useRemoteData<T>(load: (signal: AbortSignal) => Promise<T>, options: { key?: () => unknown, cache?: string, enabled?: () => boolean } = {}) {
  const cache = usePageCache()
  const data = shallowRef<T>()
  const pending = ref(false)
  const error = ref('')
  const revision = ref(0)
  const suspended = ref(false)
  onDeactivated(() => { suspended.value = true })
  onActivated(() => { suspended.value = false })
  let initialized = false, previousKey: unknown, previousRevision = 0
  watchEffect((onCleanup) => {
    const currentRevision = revision.value, key = options.key?.()
    const snapshotKey = options.cache ? options.cache + ':' + JSON.stringify(key) : undefined
    const controller = new AbortController()
    onCleanup(() => controller.abort())
    // 同资源刷新保留成功快照；资源或身份变化必须清空，避免展示上一对象的数据。
    if (!initialized || (options.key ? key !== previousKey : currentRevision === previousRevision)) {
      data.value = snapshotKey ? cache?.snapshots.get(snapshotKey) as T | undefined : undefined
    }
    initialized = true; previousKey = key; previousRevision = currentRevision
    if (suspended.value || (options.enabled && !options.enabled())) { pending.value = false; return }
    pending.value = true
    error.value = ''
    void load(controller.signal).then((result) => {
      if (!controller.signal.aborted) {
        data.value = result
        if (snapshotKey && result != null) cache?.snapshots.set(snapshotKey, result)
      }
    }).catch((cause: unknown) => {
      if (!controller.signal.aborted) error.value = operationError(cause)
    }).finally(() => {
      if (!controller.signal.aborted) pending.value = false
    })
  })
  return { data, loading: computed(() => pending.value && data.value === undefined), refreshing: computed(() => pending.value && data.value !== undefined), pending, error, refresh: () => { revision.value++ } }
}
