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
export const reasonTooLong = (reason: string) => Array.from(reason).length > 1000

/**
 * 人工核查提交：记录详情底栏与批量／解除弹窗共用。
 * 失败时结果未知，needsCheck 置位后只允许重新核对；核对后再提交仍携带旧 revision，
 * 若上次实际已生效，服务端以 409 拒绝，不会重复处置。
 */
export function useGuardDisposition() {
  const busy = ref(false), error = ref(''), needsCheck = ref(false)
  let controller: AbortController | undefined
  onScopeDispose(() => controller?.abort())
  onBeforeRouteLeave(() => !busy.value)
  onBeforeRouteUpdate(() => !busy.value)
  function reset() { controller?.abort(); error.value = ''; needsCheck.value = false }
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
    } finally { busy.value = false }
  }
  return { busy, error, needsCheck, submit, reset }
}
