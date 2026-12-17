import { computed, onScopeDispose, ref } from 'vue'
import type { Ref } from 'vue'
import { ApiError } from '@/api/request'
import { useConfirm } from '@/composables/useConfirm'
import { t } from '@/i18n'
import { operationError } from '@/utils/errors'
import type { BatchState } from './batch'

export interface BatchItem<T> {
  id: string
  label: string
  state: BatchState
  /** 只在明确失败时展示的原因；冲突与结果未知由弹窗顶部统一说明 */
  message: string
  entity: T
  /** 冲突或结果未知后自动读取的最新版本 */
  latest?: T
  reading: boolean
  readError: string
  /** 正在提交（含自动回读后重提）的项；等待中的项为 false，结果列表据此区分「处理中」与「等待中」 */
  active: boolean
}
/** 单项执行结果：返回字符串表示明确失败及原因 */
export type BatchOperation<T> = (item: BatchItem<T>, signal: AbortSignal) => Promise<void | string>
type BatchRequest<T> = (batch: BatchItem<T>[], signal: AbortSignal) => Promise<void | string>

/**
 * 批量弹窗的提交与冲突处理：
 *  - 同一请求内的项共享结果，成功项不重发；结果未知时停止后续提交，剩余项标为未执行。
 *  - 单项编辑明确因版本过期被拒时，立即回读，只有 canRetry 确认目标字段可安全合并才自动重提一次。
 *  - 其余冲突与结果未知项在执行结束后回读，供操作者对照勾选；未执行项默认勾选。
 *  - 再次提交只处理勾选项：已读取最新版本的项以最新版本为底稿，未勾选的可选项标为已放弃，不再提交；
 *    仍在读取或读取失败的项不能勾选，也不随本轮放弃，保留到重新读取后由操作者决定。
 * read 返回 'gone' 表示对象已不存在且符合本次操作结果（如删除），该项直接视为成功；
 * inspect 返回原因时表示最新版本已不适合继续本次操作（如分组已被引用），该项改为明确失败；
 * settled 返回 true 时表示最新版本已是本次目标值，再提交不会改变任何字段，该项标为已是目标值。
 * 这只是如实展示回读结果，不会重放结果未知的操作。
 */
export function useBatchQueue<T>(options: {
  id: (entity: T) => string
  label: (entity: T) => string
  read: (entity: T, signal: AbortSignal) => Promise<T | 'gone'>
  inspect?: (latest: T) => string | undefined
  settled?: (latest: T) => boolean
  canRetry?: (original: T, latest: T) => boolean
  onSaved: (ids: string[]) => void
}) {
  const items = ref([]) as Ref<BatchItem<T>[]>
  const chosen = ref(new Set<string>())
  const started = ref(false), busy = ref(false), stopped = ref(false)
  /** 本轮提前停止的原因：结果未知时自动停止，或操作者手动停止；用于说明未执行项从何而来 */
  const halt = ref<'unknown' | 'stopped' | null>(null)
  let controller = new AbortController()
  onScopeDispose(() => controller.abort())

  function reset(entities: T[]) {
    controller.abort(); controller = new AbortController()
    started.value = false; busy.value = false; stopped.value = false; halt.value = null; chosen.value = new Set()
    items.value = entities.map(entity => ({ id: options.id(entity), label: options.label(entity), state: 'pending', message: '', entity, reading: false, readError: '', active: false }))
  }
  /** 等待操作者决定的项：冲突、结果未知与未执行 */
  const awaiting = computed(() => items.value.filter(item => item.state === 'conflict' || item.state === 'unknown' || item.state === 'skipped'))
  const conflicts = computed(() => awaiting.value.filter(item => item.state === 'conflict'))
  const { confirm } = useConfirm()
  // 关闭只放弃后续提交，不能把已发出但结果未知的操作算作未执行。
  async function confirmClose() {
    if (busy.value) return false
    if (!awaiting.value.length) return true
    const counts = {
      skipped: awaiting.value.filter(item => item.state === 'skipped').length,
      conflict: conflicts.value.length,
      unknown: awaiting.value.filter(item => item.state === 'unknown').length,
    }
    const summary = Object.entries(counts).filter(([, count]) => count).map(([state, count]) => `${t('console.batch.states.' + state)} ${count}`).join(' · ')
    return confirm(t(counts.unknown ? 'console.batch.closeUnknown' : 'console.batch.closePending', { summary }))
  }
  const reading = computed(() => items.value.some(item => item.reading))
  const selectable = (item: BatchItem<T>) => !busy.value && (item.state === 'skipped' ||
    ((item.state === 'conflict' || item.state === 'unknown') && !item.reading && !item.readError && !!item.latest))
  const showChooseHint = computed(() => !reading.value && !chosen.value.size && awaiting.value.some(selectable))
  /** 下一次提交时会被放弃的项：可勾选但未勾选 */
  const discarding = computed(() => busy.value ? 0 : awaiting.value.filter(item => selectable(item) && !chosen.value.has(item.id)).length)
  function toggle(id: string) {
    const item = awaiting.value.find(item => item.id === id)
    if (item && selectable(item) && !chosen.value.delete(id)) chosen.value.add(id)
  }
  function chooseConflicts() {
    // 等整轮回读结束再全选；读取最新版本不能证明未知操作未执行，只允许逐项确认。
    if (busy.value || reading.value) return
    for (const item of conflicts.value) if (selectable(item)) chosen.value.add(item.id)
  }

  async function readLatest(item: BatchItem<T>) {
    const signal = controller.signal
    item.reading = true; item.readError = ''
    try {
      const latest = await options.read(item.entity, signal)
      if (signal.aborted) return
      if (latest === 'gone') { item.state = 'success'; item.latest = undefined; options.onSaved([item.id]); return }
      const blocked = options.inspect?.(latest)
      if (blocked) { item.state = 'failed'; item.message = blocked; item.latest = undefined }
      else if (options.settled?.(latest)) { item.state = 'settled'; item.latest = undefined; chosen.value.delete(item.id); options.onSaved([item.id]) }
      else item.latest = latest
    } catch (cause) { if (!signal.aborted) item.readError = operationError(cause) }
    finally { if (!signal.aborted) item.reading = false }
  }

  function useLatest(item: BatchItem<T>, latest: T) {
    item.entity = latest; item.label = options.label(latest); item.latest = undefined
  }

  /** 按勾选整理下一轮队列：勾选项以最新版本为底稿，未勾选的可选项标为已放弃；不可选（读取中或读取失败）的项原样保留。 */
  function prepareChosen() {
    const queue: BatchItem<T>[] = []
    for (const item of awaiting.value) {
      if (!selectable(item)) continue
      if (!chosen.value.has(item.id)) { item.state = 'abandoned'; item.latest = undefined; continue }
      queue.push(item)
    }
    chosen.value = new Set()
    return queue
  }

  function execute(operation: BatchOperation<T>) {
    return run(1, (batch, signal) => operation(batch[0]!, signal), options.canRetry)
  }

  function executeBatches(size: number, operation: BatchRequest<T>) {
    return run(size, operation)
  }

  /** 首次提交全部项，之后只提交勾选项。停止只影响尚未发出的请求。 */
  async function run(size: number, operation: BatchRequest<T>, canRetry?: typeof options.canRetry) {
    if (busy.value || reading.value || (started.value && !chosen.value.size)) return
    const queue = started.value ? prepareChosen() : [...items.value]
    if (!queue.length) return
    const signal = controller.signal, saved: string[] = []
    busy.value = true; started.value = true; stopped.value = false; halt.value = null
    for (const item of queue) { item.state = 'pending'; item.message = '' }

    // 每次等待读取前先通知列表，避免取消回读时丢失先前的成功项。
    function notifySaved() {
      if (saved.length) options.onSaved(saved.splice(0))
    }
    async function submit(batch: BatchItem<T>[], allowRetry = false) {
      try {
        const failure = await operation(batch, signal)
        if (signal.aborted) return
        for (const item of batch) {
          if (typeof failure === 'string') { item.state = 'failed'; item.message = failure; continue }
          item.state = 'success'; saved.push(item.id)
        }
      } catch (cause) {
        if (signal.aborted) return
        const rejected = cause instanceof ApiError && !!cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408
        const conflict = cause instanceof ApiError && cause.status === 409 ? cause : undefined
        // 仅首次单项编辑的 40902 可自动处理，回读期间保持处理中，避免提前计入待核对项。
        if (allowRetry && conflict?.code === 40902) return
        const state = conflict ? 'conflict' : rejected ? 'failed' : 'unknown'
        const message = state === 'failed' ? operationError(cause) : ''
        for (const item of batch) { item.state = state; item.message = message }
        // 无法确定服务端是否已提交时停止后续操作，不自动重放未知结果。
        if (!rejected) { stopped.value = true; halt.value = 'unknown' }
      }
    }
    for (let offset = 0; offset < queue.length; offset += size) {
      const batch = queue.slice(offset, offset + size)
      if (stopped.value) { for (const item of batch) item.state = 'skipped'; continue }
      // 实际发出前才采用人工确认的版本，被跳过后再继续也仍然是人工重提。
      const item = batch[0]!, confirmed = !!item.latest
      for (const entry of batch) { entry.active = true; if (entry.latest) useLatest(entry, entry.latest) }
      try {
        await submit(batch, !!canRetry && !confirmed)
        if (signal.aborted) return
        if (!canRetry || item.state !== 'pending') continue
        notifySaved()
        await readLatest(item)
        if (signal.aborted) return
        if (item.state !== 'pending') continue
        if (stopped.value || !item.latest || !canRetry(item.entity, item.latest)) {
          item.state = 'conflict'
          continue
        }
        useLatest(item, item.latest)
        await submit(batch)
        if (signal.aborted) return
      } finally {
        for (const entry of batch) entry.active = false
      }
    }
    notifySaved()
    busy.value = false
    // 未执行项默认勾选；冲突与结果未知项默认不勾选，读到最新版本后由操作者决定。
    chosen.value = new Set(items.value.filter(item => item.state === 'skipped').map(item => item.id))
    for (const item of queue) {
      if (signal.aborted) return
      // 已回读的冲突（含读取失败）不重复读取；重提会清空 latest，再次冲突仍需重新核对。
      if (item.state === 'unknown' || (item.state === 'conflict' && !item.latest && !item.readError && !item.reading)) await readLatest(item)
    }
  }

  /** 已提交过且没有待决项：本次批量操作结束 */
  const finished = computed(() => started.value && !busy.value && !awaiting.value.length)
  function stop() { if (busy.value && !stopped.value) { stopped.value = true; halt.value = 'stopped' } }
  return { items, chosen, started, busy, stopped, halt, awaiting, conflicts, reading, finished, showChooseHint, discarding, reset, selectable, toggle, chooseConflicts, readLatest, execute, executeBatches, stop, confirmClose }
}
