import { onScopeDispose, ref } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'
import { disposeGuardRecords } from '@/api/modules/guard'
import type { GuardDispositionAction, GuardDispositionTarget } from '@/api/modules/guard'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

/**
 * 服务端要求限制变更和重新处置带非空说明。待处置事件的解除与保留会由 dispositionReason 自动写入
 * 「确认误报」「确认违规」结论，补充说明可选；已办结事件解除限制和重新入队没有结论可写，须手填。
 */
export const reasonRequired = (action: GuardDispositionAction, pendingReview: boolean) =>
  action === 'reopen' || action === 'release' && !pendingReview
/** 只有待处置事件解除限制才表示确认误报。已办结事件与过期记录的限制可单独解除。 */
export function dispositionLabel(action: GuardDispositionAction, pendingReview: boolean) {
  return t(action === 'release' && pendingReview ? 'guardWorkflow.confirmRelease' : 'guardWorkflow.actions.' + action)
}
/** 将结论与人工说明一并保存，合计不得超过服务端的 1000 个 Unicode 字符上限。 */
export function dispositionReason(action: GuardDispositionAction, conclusion: GuardConclusion, note: string, pendingReview: boolean) {
  const result = action === 'resolve' ? conclusion : action === 'keep' ? 'violation' : action === 'release' && pendingReview ? 'falsePositive' : null
  return result ? [t('guardWorkflow.' + result), note.trim()].filter(Boolean).join(' · ') : note.trim()
}
export const conclusionOptions = ['falsePositive', 'violation', 'noAction'] as const
export type GuardConclusion = typeof conclusionOptions[number]
export const reasonTooLong =(reason: string) => Array.from(reason).length > 1000

/**
 * 事件处置提交：记录详情底栏与批量／解除弹窗共用。
 * 失败时结果未知，只有切换目标或读取到新快照才能重置。提交不自动重试。
 */
export function useGuardDisposition() {
  const busy = ref(false), error = ref(''), needsCheck = ref(false)
  let controller: AbortController | undefined
  onScopeDispose(() => controller?.abort())
  onBeforeRouteLeave(() => !busy.value)
  onBeforeRouteUpdate(() => !busy.value)
  function reset() { controller?.abort(); busy.value = false; error.value = ''; needsCheck.value = false }
  async function submit(targets: GuardDispositionTarget[], action: GuardDispositionAction, reason: string) {
    if (busy.value || needsCheck.value || !targets.length) return false
    controller?.abort(); controller = new AbortController(); const signal = controller.signal
    busy.value = true; error.value = ''
    try {
      await disposeGuardRecords({ targets: targets.map(target => ({ ...target })), action, reason }, { signal, silent: true, retry: false })
      return !signal.aborted
    } catch (cause) {
      if (!signal.aborted) { error.value = operationError(cause); needsCheck.value = true }
      return false
    } finally { if (!signal.aborted) busy.value = false }
  }
  return { busy, error, needsCheck, submit, reset }
}
