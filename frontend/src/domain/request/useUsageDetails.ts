import { computed, inject, onDeactivated, onScopeDispose, provide, ref, shallowRef, watch } from 'vue'
import type { InjectionKey, Ref } from 'vue'
import { getUsageRecordDetail } from '@/api/modules/usage'
import type { UsageRecordDetail } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { t } from '@/i18n'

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

type RecordPage<Row> = { items: Row[], total: number }

/** 跨页期间保留当前页和选中项。只在目标行存在时提交新序号，空页和读取失败都可原位重试。 */
export function useRequestNavigation<Row extends { id: string }>(
  page: Ref<number>, pageSize: Ref<number>, result: Readonly<Ref<RecordPage<Row> | undefined>>,
  error: Readonly<Ref<string>>, refresh: () => void,
) {
  const selection = shallowRef<{ row: Row, index: number, list: RecordPage<Row> } | null>(null)
  const target = ref<number | null>(null)
  const missing = ref(false)
  const navigating = computed(() => target.value !== null)
  const navigationError = computed(() => navigating.value
    ? error.value || (missing.value ? t('console.recordUnavailable') : '') : '')
  const list = computed(() => navigating.value ? selection.value?.list : result.value)

  function reset() {
    target.value = null
    missing.value = false
    selection.value = null
  }
  function close() {
    if (navigating.value && selection.value) page.value = Math.floor(selection.value.index / pageSize.value) + 1
    reset()
  }
  onDeactivated(close)
  function open(row: Row) {
    const value = result.value
    if (!value) return
    const index = value.items.findIndex(item => item.id === row.id)
    if (index >= 0) selection.value = { row, index: (page.value - 1) * pageSize.value + index, list: value }
  }
  function move(offset: number) {
    const selected = selection.value
    if (!selected || navigating.value) return
    const index = selected.index + offset
    if (index < 0 || index >= selected.list.total) return
    const nextPage = Math.floor(index / pageSize.value) + 1
    if (nextPage !== page.value) {
      target.value = index
      page.value = nextPage
      return
    }
    const row = selected.list.items[index % pageSize.value]
    if (row) selection.value = { ...selected, row, index }
    else { target.value = index; missing.value = true }
  }
  function retry() {
    missing.value = false
    refresh()
  }
  watch(page, () => { if (!navigating.value) reset() })
  watch(result, value => {
    if (!value) return
    const index = target.value
    if (index !== null) {
      const row = value.items[index % pageSize.value]
      if (!row || index >= value.total || row.id === selection.value?.row.id) {
        missing.value = true
        return
      }
      selection.value = { row, index, list: value }
      target.value = null
      missing.value = false
      return
    }
    page.value = Math.min(page.value, Math.max(1, Math.ceil(value.total / pageSize.value)))
    const row = value.items.find(item => item.id === selection.value?.row.id)
    if (row) open(row)
  })
  return { list, selection, navigating, navigationError, open, close, reset, move, retry }
}
