import { computed, ref, shallowRef, watchEffect } from 'vue'
import { operationError } from '@/utils/errors'

/** key 标识资源，勿把同资源的刷新锚点加入 key；load 的同步段收集查询依赖。 */
export function useRemoteData<T>(load: (signal: AbortSignal) => Promise<T>, options: { key?: () => unknown } = {}) {
  const data = shallowRef<T>()
  const pending = ref(false)
  const error = ref('')
  const revision = ref(0)
  let initialized = false, previousKey: unknown, previousRevision = 0
  watchEffect((onCleanup) => {
    const currentRevision = revision.value, key = options.key?.()
    const controller = new AbortController()
    onCleanup(() => controller.abort())
    pending.value = true
    error.value = ''
    // 同资源刷新保留成功快照；资源或身份变化必须清空，避免展示上一对象的数据。
    if (!initialized || (options.key ? key !== previousKey : currentRevision === previousRevision)) data.value = undefined
    initialized = true; previousKey = key; previousRevision = currentRevision
    void load(controller.signal).then((result) => {
      if (!controller.signal.aborted) data.value = result
    }).catch((cause: unknown) => {
      if (!controller.signal.aborted) error.value = operationError(cause)
    }).finally(() => {
      if (!controller.signal.aborted) pending.value = false
    })
  })
  return { data, loading: computed(() => pending.value && data.value === undefined), refreshing: computed(() => pending.value && data.value !== undefined), pending, error, refresh: () => { revision.value++ } }
}
