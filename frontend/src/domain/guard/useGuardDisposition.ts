import { onScopeDispose, ref } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'
import { disposeGuardRecords } from '@/api/modules/guard'
import type { GuardDispositionAction, GuardDispositionTarget } from '@/api/modules/guard'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

/** 限制变更及主动入队均须留下说明；结案可仅保存结论选项。 */
export const reasonRequired = (action: GuardDispositionAction) => action === 'keep' || action === 'release' || action === 'reopen'
/** 标记已核查时把结论选项并入说明，与服务端 1000 个 Unicode 字符上限按同一口径计算。 */
export function dispositionReason(action: GuardDispositionAction, conclusion: string, note: string) {
  return action === 'resolve' ? [t('guardWorkflow.' + conclusion), note.trim()].filter(Boolean).join(' · ') : note.trim()
}
/** 完成核查的结论选项，按“请求正常 → 判定成立但无需动作 → 已在外部处置”排列；结论只并入说明文字保存，不改变接口结构。 */
export const conclusionOptions = ['falsePositive', 'noAction', 'actionTaken'] as const
export type GuardConclusion = typeof conclusionOptions[number]
export const reasonTooLong =(reason: string) => Array.from(reason).length > 1000

/**
 * 人工核查提交：记录详情底栏与批量／解除弹窗共用。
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
