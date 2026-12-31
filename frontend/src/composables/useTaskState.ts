import { computed, inject, onScopeDispose, provide, ref, shallowRef } from 'vue'
import type { InjectionKey } from 'vue'
import { getAccountImportTasks } from '@/api/modules/accounts'
import type { AccountImportTask } from '@/api/modules/accounts'
import { getBackupTasks, getBackupRecord } from '@/api/modules/backups'
import type { BackupRecord } from '@/api/modules/backups'
import { ApiError } from '@/api/request'
import { quality, type Run } from '@/api/modules/quality'
import { operationError } from '@/utils/errors'

export const backupActive = (record: BackupRecord) => !['completed', 'failed'].includes(record.status)
// 标签页刷新后可恢复提交编号。退出管理端或切换身份时销毁，不能带到下一身份。
export const PENDING_QUALITY_CHECK = 'muxrelay-quality-pending'

function createTaskState() {
  const imports = shallowRef<AccountImportTask[]>([]), backups = shallowRef<BackupRecord[]>([])
  const importError = ref(''), backupError = ref(''), importRevision = ref(0), backupRevision = ref(0), revision = ref(0)
  const controller = new AbortController(), known = new Map<string, BackupRecord>()
  const mountedAt = Date.now()
  let timer: ReturnType<typeof setTimeout> | undefined, busy = false, again = false
  const checks = shallowRef<Run[]>([]), checkError = ref('')
  const running = computed(() => checks.value.length > 0 || imports.value.some(task => !task.finishedAt) || backups.value.some(backupActive))
  async function readChecks() {
    try {
      const limit = 100, first = await quality.history({ active: true, limit }, controller.signal)
      // 多批任务可能超过单页；翻页时新任务插入会造成重复，按检测编号去重。
      const rows = new Map(first.items.map(run => [run.id, run]))
      for (let offset = limit; offset < first.total && !controller.signal.aborted; offset += limit) {
        const page = await quality.history({ active: true, offset, limit }, controller.signal)
        for (const run of page.items) rows.set(run.id, run)
      }
      if (!controller.signal.aborted) { checks.value = [...rows.values()]; checkError.value = '' }
    } catch (cause) { if (!controller.signal.aborted) checkError.value = operationError(cause) }
  }
  function observeImport(items: AccountImportTask[]) {
    if (items.some(task => task.finishedAt && (imports.value.some(previous => previous.taskId === task.taskId && !previous.finishedAt) || (!imports.value.some(previous => previous.taskId === task.taskId) && Date.parse(task.createdAt) >= mountedAt)))) importRevision.value++
    imports.value = items
  }
  function observeBackup(record: BackupRecord) {
    const previous = known.get(record.id)
    if (previous && Date.parse(previous.updatedAt) > Date.parse(record.updatedAt)) return
    if (!previous || previous.updatedAt !== record.updatedAt || previous.status !== record.status) backupRevision.value++
    known.set(record.id, record)
    backups.value = [...known.values()]
  }
  function trackBackup(record: BackupRecord) { observeBackup(record); refresh() }
  async function readImports() {
    try {
      const value = await getAccountImportTasks({ signal: controller.signal, silent: true, retry: false })
      if (!controller.signal.aborted) { observeImport(value.items); importError.value = '' }
    } catch (cause) { if (!controller.signal.aborted) importError.value = operationError(cause) }
  }
  async function readBackups() {
    const options = { signal: controller.signal, silent: true, retry: false }
    try {
      const value = await getBackupTasks(options)
      if (controller.signal.aborted) return
      const ids = new Set(value.items.map(record => record.id))
      // 活动查询中消失只代表状态变化；已知任务继续按 ID 核对真实终态。
      const missing = [...known.values()].filter(record => backupActive(record) && !ids.has(record.id))
      const results = await Promise.allSettled(missing.map(record => getBackupRecord(record.id, options)))
      if (controller.signal.aborted) return
      value.items.filter(record => backupActive(record) || known.has(record.id) || Date.parse(record.updatedAt) >= mountedAt).forEach(observeBackup)
      for (const [index, result] of results.entries()) {
        if (result.status === 'fulfilled') observeBackup(result.value)
        else if (result.reason instanceof ApiError && result.reason.status === 404) { known.delete(missing[index]!.id); backupRevision.value++; backups.value = [...known.values()] }
        else throw result.reason
      }
      backupError.value = ''
    } catch (cause) { if (!controller.signal.aborted) backupError.value = operationError(cause) }
  }
  async function refresh() {
    if (controller.signal.aborted) return
    if (busy) { again = true; return }
    clearTimeout(timer); busy = true
    await Promise.all([readImports(), readBackups(), readChecks()])
    busy = false
    if (controller.signal.aborted) return
    revision.value++
    if (again) { again = false; void refresh() }
    else if (!document.hidden) timer = setTimeout(refresh, running.value ? 3000 : 60_000)
  }
  function visible() { clearTimeout(timer); if (!document.hidden) void refresh() }
  document.addEventListener('visibilitychange', visible)
  if (!document.hidden) void refresh()
  onScopeDispose(() => {
    controller.abort()
    clearTimeout(timer)
    document.removeEventListener('visibilitychange', visible)
    sessionStorage.removeItem(PENDING_QUALITY_CHECK)
  })
  return { imports, backups, checks, checkError, importError, backupError, importRevision, backupRevision, revision, refresh, trackBackup }
}

const key: InjectionKey<ReturnType<typeof createTaskState>> = Symbol('tasks')
// 属于当前管理端外壳；切换身份销毁数据、请求与计时器。
export function provideTaskState() { const state = createTaskState(); provide(key, state); return state }
export function useTaskState() { const state = inject(key); if (!state) throw new Error('Task state requires the admin shell'); return state }
