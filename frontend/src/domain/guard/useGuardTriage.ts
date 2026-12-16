import { computed, nextTick, reactive, ref, watch } from 'vue'
import type { GuardDispositionAction, GuardRecord } from '@/api/modules/guard'
import { t } from '@/i18n'
import { canQueueGuardRecord } from './state'
import { dispositionReason, reasonRequired, reasonTooLong, useGuardDisposition } from './useGuardDisposition'
import type { GuardConclusion } from './useGuardDisposition'

/**
 * 单条记录的人工核查状态：详情正文的“人工核查”分区填写结论与说明，底栏按钮提交，两处共用同一份状态。
 * 只有原始触发事件可处置；被已有限制拦下的后续请求没有自身证据，只提供跳转到原始事件。
 * 详情不使用缓存，只有拿到新记录才能解除提交锁。计时器引起的可选操作变化不算核对成功。
 */
export function useGuardTriage(record: () => GuardRecord | null, restrictionState: () => string, current: () => boolean) {
  const { busy, error, needsCheck, submit, reset } = useGuardDisposition()
  const note = ref(''), conclusion = ref<GuardConclusion>('noAction'), missing = ref(false), tooLong = ref(false), running = ref<GuardDispositionAction | null>(null)
  const linked = computed(() => { const value = record(); return !!value && value.workflow.eventRequestId !== value.requestId })
  // 按钮从次要到主要排列；有效限制下保留是稳妥默认，解除以危险样式区分。
  // 无需核查的记录可直接完成核查留下结论，也可稍后跟进（仅入队，不重试请求、不改变限制）。
  const actions = computed<GuardDispositionAction[]>(() => {
    const value = record()
    if (!value || linked.value) return []
    const active = restrictionState() === 'active'
    if (!value.workflow.needsReview) return canQueueGuardRecord(value) ? ['reopen', 'resolve'] : []
    if (value.workflow.status === 'pending') return active ? ['release', 'keep'] : ['resolve']
    return active ? ['reopen', 'release'] : ['reopen']
  })
  const hint = computed(() => linked.value ? t('guardWorkflow.linkedHint') : t('guardWorkflow.notRequiredHint'))
  const firstQueue = computed(() => record()?.workflow.status === 'not_required')
  // 占位提示说明本次可选动作对说明的要求：全部必填、全部选填，或仅稍后跟进必填。
  const placeholder = computed(() => {
    const required = actions.value.filter(reasonRequired).length
    return t(required === 0 ? 'guardWorkflow.reasonHint' : required === actions.value.length ? 'guardWorkflow.reasonRequiredHint' : 'guardWorkflow.queueReason')
  })
  // 缺少必填说明只标红输入框；超长与提交失败才显示文字。
  const message = computed(() => tooLong.value ? t('guardWorkflow.reasonTooLong') : error.value)
  watch(record, (value, previous) => {
    reset()
    if (value?.requestId === previous?.requestId && JSON.stringify(value?.workflow) === JSON.stringify(previous?.workflow)) return
    note.value = ''; conclusion.value = 'noAction'; missing.value = false; tooLong.value = false
  })
  watch([note, conclusion], () => { missing.value = false; tooLong.value = false })

  /** 校验并提交；返回是否已处置成功。缺少必填说明时聚焦说明输入框。 */
  async function run(action: GuardDispositionAction) {
    const value = record()
    if (!value || !current() || busy.value || needsCheck.value || !actions.value.includes(action)) return false
    const reason = dispositionReason(action, conclusion.value, note.value)
    if (reasonRequired(action) && !note.value.trim()) { missing.value = true; await nextTick(); document.getElementById('guard-triage-note')?.focus(); return false }
    if (reasonTooLong(reason)) { tooLong.value = true; return false }
    const { eventRequestId, revision, restriction } = value.workflow
    running.value = action
    const ok = await submit([{ requestId: eventRequestId, revision, lockId: restriction?.lockId, lockRevision: restriction?.revision }], action, reason)
    running.value = null
    return ok
  }
  return reactive({ busy, error, needsCheck, note, conclusion, missing, running, linked, actions, hint, firstQueue, placeholder, message, run })
}
export type GuardTriage = ReturnType<typeof useGuardTriage>
