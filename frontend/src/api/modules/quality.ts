import request from '@/api/request'
import { API_BASE_URL } from '@/api/constants'

export type Project = 'dubias' | 'ccfingerprint' | 'iqbench' | 'drawing'
export type ArtworkFormat = 'svg' | 'html'
export type DrawingFormat = ArtworkFormat | 'auto'
export type Level = 'quick' | 'standard' | 'full'
export interface Selection {
  provider: string
  model: string
  effort: string | null
  accountIds: string[]
  module: Project
  level: Level
  parallel: number
}
/** listed：指纹库是否收录映射后的型号；unsupported：不支持该模型的账号 ID */
export interface Model { model: string, upstreamModel: string, efforts: string[], listed: boolean, unsupported: string[] }
export interface Question { module: Project, id: string, prompt: string, system: string, rule: string, expected: string, count: number | null, difficulty: number | null }
/** 服务端冻结的题目，15 分钟内可提交 */
export interface Draft { submissionId: string, module: Project, level: Level, version: string, seed: number, questions: Question[], createdAt: string }
export type Submission = Omit<Selection, 'module' | 'level'> & { submissionId: string, upstreamModel: string }
export interface Plan {
  selection: Selection
  submissionId: string
  upstreamModel: string
  seed: number
  version: string
  questions: Question[]
  /** 首次提交时的设置，历史任务可能没有保存。 */
  timeouts?: { firstResponseSeconds: number, idleSeconds: number }
}
export interface Failure { code: string, status: number | null, until: string | null }
export interface Attempt {
  sendState: 'local' | 'not_sent' | 'ambiguous' | 'unknown' | 'sent'
  elapsedMs: number
  error: Failure | null
  request: unknown
  decision: 'terminal' | 'cooldown' | 'unsent' | 'rejected' | 'unproven' | 'prohibited' | 'limit' | 'tooLong'
  retryInMs: number | null
  waitedMs: number | null
}
export interface Item {
  index: number
  status: string
  answer: string
  /** 只用服务端校验并重建的整页 HTML 或独立 SVG，不能将 answer 当成作品插入文档。 */
  artwork?: string
  artworkFormat?: ArtworkFormat
  /** 回看时重新通过安全校验的作品，独立于检测时的作品、状态和结论。 */
  revalidatedArtwork?: { format: ArtworkFormat, content: string }
  request: unknown
  elapsedMs: number
  inputTokens: number | null
  outputTokens: number | null
  responseModel: string | null
  finish: string | null
  error: Failure | null
  grade?: { score: number, max: number, extracted: string, reason: string } | null
  diagnostic?: { parsed_numbers: number, accepted: boolean, minimum_numbers: number, used_numbers?: number[], sdk?: unknown } | null
  attempts: Attempt[]
}
/** 检测完成时的快照，history 从旧到新，不含本次 */
export interface Outcome {
  valid: number
  total: number
  correct: number | null
  baseline: number | null
  history: { runId: string, correct: number, at: string }[]
  prediction: string | null
  probability: number | null
  target: string | null
}
export interface Run {
  taskId: string
  id: string
  provider: string
  accountId: string
  accountName: string
  model: string
  upstreamModel: string
  effort: string | null
  level: Level
  parallel: number
  status: string
  completed: number
  total: number
  verdict: string
  error: Failure | null
  createdAt: string
  bankVersion: string | null
  outcome: Outcome | null
  fingerprint?: { results: { model: string, score: number, probability: number | null }[] } | null
  module: Project
  /** 同一账号重复作答同一套推理测试题，不计入以后的参考成绩 */
  repeat: boolean
  /** 鹈鹕测试使用的提示词，随摘要返回，用于归类同一题目的作品 */
  prompt?: string
}
export interface Task { status: string, plan: Plan, runs: Run[], runId: string | null, items: Item[] }
export interface HistoryPage { items: Run[], total: number, summary: Record<string, number> }
export interface Library { current: string, latest: string | null, previous: string | null, previousVersion: string | null, auto: boolean, models: string[], result: string, failed: boolean, checked: string | null, digest: string }
export type LiveEvent = { type: 'snapshot', task: Task } | { type: 'delta', runId: string, index: number, text: string, length: number } | { type: 'item', runId: string, item: Item } | { type: 'finished' } | { type: 'run', run: Run }
const root = '/api/admin/quality-checks'
const read = <T>(path: string, params?: object, signal?: AbortSignal) => request<T>({ url: root + path, params, signal, silent: true, retry: false })
const write = <T>(path: string, data: object) => request<T>({ url: root + path, method: 'POST', data, retry: false, silent: true })
export const quality = {
  options: (provider: string) => read<{ models: Model[] }>('/options', { provider }),
  preview: (module: Exclude<Project, 'drawing'>, level: Level) => write<Draft>('/preview', { module, level }),
  /** 沿用某次检测的题目 */
  repeat: (task: string) => write<Draft>('/preview', { from: task }),
  drawing: (prompt: string, format: DrawingFormat) => write<Draft>('/preview', { module: 'drawing', prompt, format }),
  submit: (submission: Submission) => write<Task>('/tasks', submission),
  resolve: (submissionId: string) => write<Task | null>('/resolve', { submissionId }),
  history: (params: { provider?: string, module?: Project, accountId?: string, latest?: boolean, active?: boolean, offset?: number, limit?: number, search?: string, verdict?: string }, signal?: AbortSignal) => read<HistoryPage>('/history', params, signal),
  detail: (id: string, runId?: string, signal?: AbortSignal) => read<Task>('/tasks/' + encodeURIComponent(id), { runId: runId || undefined }, signal),
  stop: (id: string) => write('/tasks/' + encodeURIComponent(id) + '/stop', {}),
  events: (id: string, runId: string) => new EventSource(API_BASE_URL + root + '/tasks/' + encodeURIComponent(id) + '/events?runId=' + encodeURIComponent(runId), { withCredentials: true }),
  library: () => read<Library>('/library'),
  update: (action: string) => write<Library>('/library', { action }),
}
