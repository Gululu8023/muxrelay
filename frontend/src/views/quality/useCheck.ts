import { computed, onScopeDispose, ref, watch } from 'vue'
import { ApiError } from '@/api/request'
import { quality, type Item, type LiveEvent, type Run, type Task } from '@/api/modules/quality'
import { failureText, isActive } from './present'

const finished = (item?: Item) => !!item && item.status !== 'running' && item.status !== 'waiting'

/** 读取一次检测并接收实时进度，没有目标时清空。断线后由服务端快照恢复，切换目标时保留原内容直到新数据到达，调用方按检测编号判断是否已是新数据。 */
export function useCheck(target: () => { task: string, run: string } | undefined, progress: (runs: Run[]) => void) {
  const task = ref<Task>(), items = ref<Record<number, Item>>({}), error = ref(''), reconnecting = ref(false)
  const run = computed(() => task.value?.runs.find(r => r.id === task.value?.runId))
  // 已接收的 UTF-8 字节数，用于丢弃快照中已包含的增量。
  const received = new Map<number, number>()
  let stream: EventSource | undefined, revision = 0, retry: ReturnType<typeof setTimeout> | undefined

  function put(item: Item) {
    items.value[item.index] = item
    received.set(item.index, new TextEncoder().encode(item.answer).length)
  }
  function apply(data: Task) {
    items.value = {}
    received.clear()
    data.items.forEach(put)
    task.value = data
    progress(data.runs)
  }
  function count() {
    if (run.value && isActive(run.value)) run.value.completed = Object.values(items.value).filter(i => finished(i) && i.status !== 'cancelled').length
  }
  function receive(event: LiveEvent) {
    if (event.type === 'snapshot') {
      apply(event.task)
      count()
      if (event.task.status !== 'running') stream?.close()
    } else if (event.type === 'finished') {
      void load()
    } else if (event.type === 'run') {
      const at = task.value?.runs.findIndex(r => r.id === event.run.id) ?? -1
      if (at < 0) return
      const completed = task.value!.runs[at]!.completed
      task.value!.runs[at] = isActive(event.run) ? { ...event.run, completed: Math.max(completed, event.run.completed) } : event.run
      progress([task.value!.runs[at]!])
      // 指纹排名和样本诊断在全部题目结束后才生成，需要重新读取。
      if (!isActive(event.run) && event.run.id === task.value!.runId) void load()
    } else if (event.runId !== task.value?.runId) {
      return
    } else if (event.type === 'item') {
      const old = items.value[event.item.index]
      if (finished(old) && !finished(event.item)) return
      if (old && old.attempts.length > event.item.attempts.length) return
      if (old?.status === 'running' && event.item.status === 'waiting' && old.attempts.length === event.item.attempts.length) return
      // 同一次回答的后续通知只补充请求体，正文以增量为准；重试时状态先变为 waiting，会整体替换。
      if (old?.status === 'running' && event.item.status === 'running' && old.attempts.length === event.item.attempts.length) old.request ??= event.item.request
      else put(event.item)
      count()
    } else {
      const item = items.value[event.index]
      if (item?.status !== 'running' || (received.get(event.index) ?? 0) >= event.length) return
      item.answer += event.text
      received.set(event.index, event.length)
    }
  }
  async function load() {
    const current = ++revision, wanted = target()
    stream?.close()
    clearTimeout(retry)
    error.value = ''
    if (!wanted) {
      task.value = undefined
      items.value = {}
      reconnecting.value = false
      return
    }
    const { task: id, run: runId } = wanted
    try {
      let data = await quality.detail(id, runId)
      if (current === revision && !data.runId && data.runs[0]) data = await quality.detail(id, data.runs[0].id)
      if (current !== revision) return
      apply(data)
      reconnecting.value = false
      if (data.status !== 'running' || !data.runId) return
      const source = stream = quality.events(id, data.runId)
      source.onopen = () => { if (current === revision) reconnecting.value = false }
      source.onmessage = (e) => { if (current === revision) receive(JSON.parse(e.data) as LiveEvent) }
      source.onerror = () => {
        if (current !== revision) return
        reconnecting.value = true
        // 服务端拒绝连接时浏览器不再自动重连。
        if (source.readyState === EventSource.CLOSED) retry = setTimeout(load, 5000)
      }
    } catch (e) {
      if (current !== revision) return
      error.value = failureText(e)
      // 终态通知和切换账号都已关闭旧 SSE。回读失败时仅靠浏览器重连无法恢复。
      reconnecting.value = !(e instanceof ApiError && [400, 401, 403, 404].includes(e.status))
      if (reconnecting.value) retry = setTimeout(load, 5000)
    }
  }
  watch(() => { const wanted = target(); return wanted ? wanted.task + '/' + wanted.run : '' }, load, { immediate: true, flush: 'sync' })
  onScopeDispose(() => { revision++; stream?.close(); clearTimeout(retry) })
  return { task, run, items, error, reconnecting, load }
}
