import { Bird, Fingerprint, Lightbulb, Puzzle } from '@lucide/vue'
import { ApiError } from '@/api/request'
import type { Account } from '@/api/modules/accounts'
import type { Failure, Item, Level, Outcome, Project, Question, Run } from '@/api/modules/quality'
import { formatDate, t } from '@/i18n'
import type { Tone } from '@/ui'
import { operationError } from '@/utils/errors'

export const PROJECTS: { key: Project, name: string, use: string, icon: object }[] = [
  { key: 'dubias', name: 'quality.fingerprint', use: 'quality.fingerprintUse', icon: Fingerprint },
  { key: 'ccfingerprint', name: 'quality.reasoning', use: 'quality.reasoningUse', icon: Lightbulb },
  { key: 'iqbench', name: 'quality.classic', use: 'quality.classicUse', icon: Puzzle },
  { key: 'drawing', name: 'quality.drawing', use: 'quality.drawingUse', icon: Bird },
]
export const projectOf = (key: Project) => PROJECTS.find(p => p.key === key)!
export const projectName = (key: Project) => t(projectOf(key).name)
export const LEVELS: Level[] = ['quick', 'standard', 'full']
export const providerName = (provider: string) => provider === 'openai' ? 'OpenAI' : 'Anthropic'

export type Verdict = 'stable' | 'drawn' | 'retest' | 'baseline' | 'unknown' | 'failed' | 'running' | 'queued' | 'interrupted' | 'cancelled'
export const TONES: Record<Verdict, Tone> = { stable: 'ok', drawn: 'info', retest: 'warn', baseline: 'info', unknown: 'neutral', failed: 'danger', running: 'accent', queued: 'neutral', interrupted: 'danger', cancelled: 'neutral' }

/** 检测接口的冲突都有具体说明，不使用全站通用的冲突文案。 */
export const failureText = (error: unknown) => error instanceof ApiError && error.status === 409 ? error.message : operationError(error)

export const isActive = (run: Run) => run.status === 'running' || run.status === 'queued'
export const verdictOf = (run: Run) => (['queued', 'running', 'interrupted', 'cancelled'].includes(run.status) ? run.status : run.verdict) as Verdict
export const accountName = (run: Run) => run.accountName.trim() || run.accountId
/** 与账号管理列表一致，依次取名称、邮箱前缀和 ID。公共的 accountLabel 使用完整邮箱，不适用于这里。 */
export const shortName = (account: Pick<Account, 'name' | 'email' | 'id'>) => account.name.trim() || account.email?.split('@')[0]?.trim() || account.id
/** UUIDv7 前缀是时间，展示随机后缀方便区分同时提交的批次。操作仍使用完整 taskId。 */
export function batchOf(run: Run) {
  const number = '#' + run.taskId.slice(-12)
  const project = projectName(run.module)
  // 批次摘要不带提示词，账号名本身是邮箱时也只显示前缀。
  const account = accountName(run).split('@', 1)[0]?.trim() || '—'
  const model = run.model === run.upstreamModel ? run.model : t('quality.mapped', { model: run.model, target: run.upstreamModel })
  return { number, project, account, model, label: [project, number, model, account].join(' · ') }
}
/** 执行完成也可能有截断或无法提取的答案，缺题的成绩不能与历史比较。 */
export const hasScore = (outcome?: Outcome | null): outcome is Outcome & { correct: number } => outcome?.correct != null && outcome.total > 0 && outcome.valid === outcome.total
/** 重复作答不计入参考成绩，积累进度停在原处。 */
const baselineStep = (run: Run) => (run.repeat ? run.outcome!.history.length : Math.min(5, run.outcome!.history.length + 1)) + '/5'

/** 与映射后的实际模型比较，公开名称映射到其他模型不算不符。 */
export function identity(run?: Run): { state: 'match' | 'mismatch' | 'unlisted' | 'none', actual: string | null, target: string } {
  const outcome = run?.outcome, target = outcome?.target ?? run?.upstreamModel ?? ''
  if (!outcome?.prediction) return { state: 'none', actual: null, target }
  if (!outcome.target) return { state: 'unlisted', actual: null, target }
  return { state: outcome.prediction === outcome.target ? 'match' : 'mismatch', actual: outcome.prediction, target }
}

/** 列表中使用的短结论与成绩。未结束时成绩位置显示完成进度。 */
export function summaryOf(run: Run): { verdict: Verdict, tone: Tone, label: string, score: string } {
  const verdict = verdictOf(run), tone = TONES[verdict], label = t('quality.' + verdict)
  if (verdict === 'queued') return { verdict, tone, label, score: '' }
  if (verdict === 'running') return { verdict, tone, label, score: `${run.completed}/${run.total}` }
  if (['failed', 'interrupted', 'cancelled'].includes(verdict)) return { verdict, tone, label, score: '' }
  if (run.module === 'dubias') return { verdict, tone, label: t({ match: 'quality.matchedShort', mismatch: 'quality.mismatchedShort', unlisted: 'quality.notListed', none: 'quality.unidentified' }[identity(run).state]), score: '' }
  // 回看时可能重新得到安全预览。摘要只显示检测时的判定，unknown 不能推断为没有作品。
  if (run.module === 'drawing') return { verdict, tone, label, score: '' }
  return { verdict, tone, label: verdict === 'baseline' ? label + ' ' + baselineStep(run) : label, score: hasScore(run.outcome) ? `${run.outcome.correct}/${run.outcome.total}` : '' }
}
/** 结果区的完整结论，没有检测时为待检测。 */
export function statusOf(run?: Run) {
  if (!run) return t('quality.pending')
  const { verdict, label } = summaryOf(run)
  if (run.module === 'dubias' && (verdict === 'stable' || verdict === 'retest')) return t(verdict === 'stable' ? 'quality.matched' : 'quality.mismatched')
  if (run.module === 'ccfingerprint' || run.module === 'iqbench') {
    if (verdict === 'retest') return t('quality.below', { n: (run.outcome?.baseline ?? 0) - (run.outcome?.correct ?? 0) })
    if (verdict === 'unknown' && run.outcome) return t('quality.invalid', { n: run.outcome.total - run.outcome.valid })
  }
  return label
}
/** 检测条件，检测前后使用同一格式 */
export const conditionOf = (model: string, upstream: string, effort?: string | null) => [
  upstream === model ? model : t('quality.mapped', { model, target: upstream }),
  t('quality.effortOf', { effort: effort || t('quality.default') }),
].join(' · ')
/** 检测条件与时间 */
export const metaOf = (run: Run) => [
  conditionOf(run.model, run.upstreamModel, run.effort), formatDate(run.createdAt), run.repeat ? t('quality.repeated') : '',
].filter(Boolean).join(' · ')

/** 失败原因与可以采取的处理，没有明确处理办法时只说明原因。 */
const FAILURES: Record<string, { text: string, advice?: string }> = {
  rate_limited: { text: 'errorRate' },
  cooldown: { text: 'errorCooldown' },
  quota_paused: { text: 'errorQuotaPaused' },
  quota_exhausted: { text: 'errorQuota' },
  unauthorized: { text: 'errorAuth', advice: 'adviceAccount' },
  forbidden: { text: 'errorForbidden' },
  upstream_model_rejected: { text: 'errorUpstreamModel' },
  account_disabled: { text: 'errorDisabled' },
  account_banned: { text: 'errorBanned' },
  account_unverified: { text: 'errorUnverified' },
  account_missing: { text: 'errorMissing' },
  credential_invalid: { text: 'errorCredential', advice: 'adviceAuth' },
  unsupported_account: { text: 'errorUnsupportedAccount' },
  account_unavailable: { text: 'errorAccount', advice: 'adviceAccount' },
  scope_unavailable: { text: 'errorScope', advice: 'adviceRefresh' },
  selection_failed: { text: 'errorSelection', advice: 'adviceAccount' },
  mapping_changed: { text: 'errorMapping', advice: 'adviceRefresh' },
  model_restricted: { text: 'errorModelRestricted' },
  model_unavailable: { text: 'errorModelUnavailable', advice: 'adviceRefresh' },
  effort_unavailable: { text: 'errorEffort', advice: 'adviceRefresh' },
  invalid_request: { text: 'errorRequest' },
  account_busy: { text: 'errorBusy', advice: 'adviceLater' },
  proxy: { text: 'errorProxy', advice: 'adviceProxy' },
  connect_failed: { text: 'errorConnect', advice: 'adviceNetwork' },
  connect_timeout: { text: 'errorConnectTimeout', advice: 'adviceNetwork' },
  service_unavailable: { text: 'errorService', advice: 'adviceLater' },
  blocked: { text: 'errorBlocked', advice: 'adviceBlocked' },
  not_sent: { text: 'errorUnsent', advice: 'adviceLater' },
  timeout: { text: 'errorTimeout', advice: 'adviceLater' },
  transport_timeout: { text: 'errorTransportTimeout', advice: 'adviceNetwork' },
  first_response_timeout: { text: 'errorFirstResponseTimeout' },
  generation_idle_timeout: { text: 'errorGenerationIdleTimeout' },
  stream_interrupted: { text: 'errorStreamInterrupted', advice: 'adviceNetwork' },
  upstream: { text: 'errorUpstream' },
}
/** 旧记录可能缺少请求体或发送状态。只有每次尝试都明确未发出时才给出此结论。 */
export function neverSent(item?: Item) {
  return !!item?.attempts.length && ['failed', 'waiting', 'cancelled'].includes(item.status)
    && item.attempts.every(a => a.sendState === 'not_sent' || a.sendState === 'local')
}
export function errorText(error: Failure, item?: Item) {
  return [
    t('quality.' + (FAILURES[error.code]?.text ?? 'errorUnknown')),
    error.status ? 'HTTP ' + error.status : '',
    error.code !== 'not_sent' && neverSent(item) ? t('quality.errorUnsent') : '',
    error.until ? t('quality.errorUntil', { time: formatDate(error.until) }) : '',
  ].filter(Boolean).join(' · ')
}
/** 未能完成检测的原因与处理建议 */
export function troubleOf(run: Run) {
  if (run.status === 'interrupted') return t('quality.interruptedAdvice')
  if (!run.error || isActive(run) || run.status === 'cancelled') return ''
  const advice = FAILURES[run.error.code]?.advice
  return errorText(run.error) + (advice ? t('quality.comma') + t('quality.' + advice) : '')
}

export type Cell = 'ok' | 'wrong' | 'void' | 'error' | 'run' | 'hold' | 'stop' | 'wait'
export const CELL_TONES: Record<Cell, Tone> = { ok: 'ok', wrong: 'danger', void: 'warn', error: 'danger', run: 'accent', hold: 'accent', stop: 'neutral', wait: 'neutral' }
export function cellOf(item?: Item): Cell {
  switch (item?.status) {
    case undefined: return 'wait'
    case 'running': return 'run'
    case 'waiting': return 'hold'
    case 'completed': return item.grade && item.grade.score < item.grade.max ? 'wrong' : 'ok'
    case 'unscorable': case 'truncated': return 'void'
    case 'failed': return 'error'
    default: return 'stop'
  }
}

/** 题目与作答的统一视图。没有 run 时为待检测的题目。 */
export interface Sheet { project: Project, run?: Run, questions: Question[], items: Record<number, Item> }
export interface Row {
  index: number, question: Question, item?: Item, cell: Cell, label: string, tone: Tone
  /** 已得到回答，无论能否判分 */
  done: boolean, answer: string, reply: string, time: string, tokens: string, note: string
}
function cellLabel(sheet: Sheet, cell: Cell, item?: Item) {
  if (cell === 'stop') return t(item?.status === 'interrupted' ? 'quality.interrupted' : 'quality.cancelled')
  if (cell === 'wait') return t(!sheet.run ? 'quality.pending' : isActive(sheet.run) ? 'quality.cellPending' : 'quality.cellWait')
  if (item?.status === 'truncated') return t('quality.cellCut')
  if (cell === 'error' && item?.answer) return t('quality.partialReply')
  if (sheet.project === 'dubias' && (cell === 'ok' || cell === 'void')) {
    if (cell === 'void' || item?.diagnostic?.accepted === false) return t('quality.cellBadSample')
    // 回答结束后，需等三份样本联合分析，才能确认这一份是否被采用。
    return t(item?.diagnostic?.accepted ? 'quality.cellSample' : 'quality.cellReceived')
  }
  return t({ ok: 'quality.cellOk', wrong: 'quality.cellWrong', void: 'quality.cellVoid', error: 'quality.cellError', run: 'quality.cellRun', hold: 'quality.cellHold' }[cell])
}
/** 已有正文时保留原文，另列中断原因，不把半截回答当成答错。 */
function noteOf(item?: Item) {
  const sample = item?.diagnostic, retries = (item?.attempts.length ?? 0) - 1
  if (item?.status === 'failed' && item.answer && item.error) return errorText(item.error, item)
  if (item?.grade?.reason === 'half') return t('quality.gradeHalf')
  if (item?.grade?.reason === 'memorized') return t('quality.gradeMemorized')
  if (item?.answer && item.status === 'unscorable' && sample && sample.parsed_numbers < sample.minimum_numbers) return t('quality.fewNumbers', { n: sample.parsed_numbers, min: sample.minimum_numbers })
  return item?.error && retries > 0 ? t('quality.retried', { n: retries }) : ''
}
/**
 * 指纹样本的有效数字数量，规则与服务端 lmfpd::parse_numbers 一致，使实时计数与最终判定相同：
 * 只计 1 到 355，数字之间出现文字即断开，取最长的一段。
 */
export function countNumbers(text: string) {
  let best = 0, current = 0, end = 0
  for (const match of text.matchAll(/[0-9]+/g)) {
    if (current && /\p{L}/u.test(text.slice(end, match.index))) { best = Math.max(best, current); current = 0 }
    const value = Number(match[0])
    if (value >= 1 && value <= 355) current++
    end = match.index + match[0].length
  }
  return Math.max(best, current)
}
export const secondsOf = (item?: Item) => item?.elapsedMs ? t('quality.seconds', { n: (item.elapsedMs / 1000).toFixed(1) }) : ''
export function rowsOf(sheet: Sheet): Row[] {
  return sheet.questions.map((question, index) => {
    const item = sheet.items[index], cell = cellOf(item), label = cellLabel(sheet, cell, item), done = ['ok', 'wrong', 'void'].includes(cell)
    return {
      index, question, item, cell, label, done,
      tone: sheet.project === 'dubias' && cell === 'ok' ? 'info' : CELL_TONES[cell],
      answer: item?.grade?.extracted || (cell === 'void' ? t('quality.noExtract') : '—'),
      reply: item?.answer || (item?.error ? errorText(item.error, item) : ''),
      time: done ? secondsOf(item) : '', note: noteOf(item),
      tokens: item?.outputTokens == null ? '' : t('quality.tokens', { n: item.outputTokens }),
    }
  })
}
/** 运行时是进度，只有完整作答才显示可比成绩。服务重启可能只来得及保存逐题判分。 */
export function scoreOf(sheet: Sheet, rows: Row[]) {
  const run = sheet.run
  if (!run) return { value: rows.length, suffix: t('quality.unit') }
  if (isActive(run)) return { value: run.completed, suffix: '/' + run.total }
  if (run.status === 'completed' && hasScore(run.outcome)) return { value: run.outcome.correct, suffix: '/' + run.outcome.total }
  const valid = run.outcome?.valid ?? rows.filter(r => r.item?.grade).length
  const correct = run.outcome?.correct ?? rows.filter(r => r.item?.grade && r.cell === 'ok').length
  return { value: '', suffix: valid ? t('quality.partial', { valid, correct }) : t('quality.noScore') }
}

/** 题目 ID 形如 crt-L2 或 crt-L2-1 */
export const questionTitle = (question: Question) => t('quality.name.' + question.id.split('-')[0])
