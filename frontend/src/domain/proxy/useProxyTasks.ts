import { inject, provide, ref } from 'vue'
import type { InjectionKey } from 'vue'
import type { TestRow } from './ProxyTestResults.vue'

function createProxyTasks() {
  const tasks = ref<{ id: string, rows: TestRow[] }[]>([])
  const selected = ref<string | null>(null)
  function start(rows: TestRow[]) {
    const id = crypto.randomUUID()
    tasks.value.push({ id, rows: rows.map(row => ({ ...row })) })
    selected.value = id
    return id
  }
  function update(id: string, rows: TestRow[]) {
    const task = tasks.value.find(task => task.id === id)!
    task.rows = rows.map(row => ({ ...row }))
  }
  function dismiss(id: string) { tasks.value = tasks.value.filter(task => task.id !== id) }
  return { tasks, selected, start, update, dismiss }
}
const key: InjectionKey<ReturnType<typeof createProxyTasks>> = Symbol('proxy-tasks')
// 任务仅属于当前管理端外壳，身份切换销毁；不把批量结果写入全局单例或本地存储。
export function provideProxyTasks() { provide(key, createProxyTasks()) }
export function useProxyTasks() { return inject(key)! }
