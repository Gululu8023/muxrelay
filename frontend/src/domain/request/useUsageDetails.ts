import { inject, onScopeDispose, provide } from 'vue'
import type { InjectionKey } from 'vue'
import { getUsageRecordDetail } from '@/api/modules/usage'
import type { UsageRecordDetail } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'

type Entry = { controller: AbortController, users: Set<symbol>, promise: Promise<UsageRecordDetail>, value?: UsageRecordDetail, expiresAt: number }
type Reader = (id: string, signal: AbortSignal, fresh: boolean) => Promise<UsageRecordDetail>
const detailKey: InjectionKey<Reader> = Symbol('usageDetails')

/** 每页共用费用、耗时和完整详情；卸载即清空，权限/身份切换不共享历史响应。 */
export function provideUsageDetails() {
  const entries = new Map<string, Entry>()
  onScopeDispose(() => { entries.forEach(entry => entry.controller.abort()); entries.clear() })
  provide(detailKey, (id, signal, fresh) => {
    signal.throwIfAborted()
    let entry = entries.get(id)
    // 显式刷新不复用旧的在途读取；旧订阅可完成，但不能覆盖新缓存。
    if (entry && (fresh || (entry.value && entry.expiresAt <= Date.now()))) { entries.delete(id); entry = undefined }
    if (entry?.value) return Promise.resolve(entry.value)
    if (!entry) {
      const controller = new AbortController()
      const created: Entry = { controller, users: new Set(), expiresAt: 0, promise: getUsageRecordDetail({ id }, { signal: controller.signal, silent: true }) }
      entry = created
      entries.set(id, created)
      created.promise = created.promise.then(value => {
        // 运行中、尝试尚不完整或计费/上下文待补全的记录只合并在途读取，重新打开必须向服务端核对。
        if (entries.get(id) === created) {
          if (value.logicalOutcome !== 'running' && value.attemptsComplete && value.billing && value.executionContext) {
            created.value = value; created.expiresAt = Date.now() + 60_000
            while (entries.size > 100) {
              const oldest = [...entries].find(([, item]) => !!item.value)
              if (!oldest) break
              entries.delete(oldest[0])
            }
          } else entries.delete(id)
        }
        return value
      }, cause => { if (entries.get(id) === created) entries.delete(id); throw cause })
    }
    const current = entry, user = Symbol()
    current.users.add(user)
    return new Promise((resolve, reject) => {
      function release() { current.users.delete(user); signal.removeEventListener('abort', abort) }
      function abort() {
        release()
        if (!current.users.size && !current.value) { current.controller.abort(); if (entries.get(id) === current) entries.delete(id) }
        reject(signal.reason)
      }
      signal.addEventListener('abort', abort, { once: true })
      current.promise.then(value => { release(); if (!signal.aborted) resolve(value) }, cause => { release(); if (!signal.aborted) reject(cause) })
    })
  })
}

export function useUsageDetail(id: () => string | undefined) {
  const read = inject(detailKey)
  if (!read) throw new Error('Usage detail provider is missing')
  let fresh = false
  const remote = useRemoteData(signal => {
    const recordId = id(), bypass = fresh
    fresh = false
    return recordId ? read(recordId, signal, bypass) : Promise.resolve(null)
  }, { key: id })
  return { ...remote, refresh: () => { fresh = true; remote.refresh() } }
}
