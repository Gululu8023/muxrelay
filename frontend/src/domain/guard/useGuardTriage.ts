import { computed, nextTick, reactive, ref, watch } from 'vue'
import type { GuardDispositionAction, GuardRecord } from '@/api/modules/guard'
import { t } from '@/i18n'
import { dispositionReason, reasonRequired, reasonTooLong, useGuardDisposition } from './useGuardDisposition'
import type { GuardConclusion } from './useGuardDisposition'

/** 底栏的一个处置按钮。按结论拆分，点击即提交。 */
export interface GuardTriageChoice { key: string, action: GuardDispositionAction, conclusion?: GuardConclusion }
const choice = (action: GuardDispositionAction, conclusion?: GuardConclusion): GuardTriageChoice => ({ key: conclusion ? action + ':' + conclusion : action, action, conclusion })

/**
 * 事件处置页的单条提交状态，供详情底栏的说明输入与处置按钮共用。
 * 只有原始触发事件可处置；被已有限制拦下的后续请求没有自身证据，只提供跳转到原始事件。
 * 详情不使用缓存，只有拿到新记录才能解除提交锁。计时器引起的可选操作变化不算核对成功。
 */
export function useGuardTriage(record: () => GuardRecord | null, restrictionState: () => string, current: () => boolean) {
  const { busy, error, needsCheck, submit, reset } = useGuardDisposition()
  const note = ref(''), missing = ref(false), tooLong = ref(false), running = ref<string | null>(null)
  const linked = computed(() => { const value = record(); return !!value && value.workflow.eventRequestId !== value.requestId })
  const pendingReview = computed(() => !linked.value && record()?.workflow.status === 'pending')
  const processed = computed(() => !linked.value && record()?.workflow.status === 'processed')
  const canRelease = computed(() => restrictionState() === 'active')
  const followup = ref<'reopen' | 'release' | null>(null)
  // 待处置事件有限制时，确认误报即解除、确认违规即保留；没有限制时三种结论均完成处置。
  const choices = computed<GuardTriageChoice[]>(() => {
    const value = record()
    if (!value?.workflow.needsReview || linked.value) return []
    if (pendingReview.value) return canRelease.value ? [choice('release'), choice('keep')] : [choice('resolve', 'noAction'), choice('resolve', 'falsePositive'), choice('resolve', 'violation')]
    // 已处置事件仅在主动选择重开或解除后显示输入。提交或核对期间限制到期也须保留失败提示。
    if (followup.value === 'reopen') return [choice('reopen')]
    if (followup.value === 'release' && (canRelease.value || busy.value || needsCheck.value)) return [choice('release')]
    return []
  })
  const hint = computed(() => {
    if (choices.value.length) return null
    if (processed.value) return t(canRelease.value ? 'guardWorkflow.retainedHint' : 'guardWorkflow.completedHint')
    return linked.value ? t('guardWorkflow.linkedHint') : t('guardWorkflow.notRequiredHint')
  })
  const placeholder = computed(() => t(pendingReview.value ? 'guardWorkflow.reasonHint' : 'guardWorkflow.reasonRequiredHint'))
  // 缺少必填说明只标红输入框；超长与提交失败才显示文字。
  const message = computed(() => tooLong.value ? t('guardWorkflow.reasonTooLong') : error.value)
  watch(record, (value, previous) => {
    reset()
    if (value?.requestId === previous?.requestId && JSON.stringify(value?.workflow) === JSON.stringify(previous?.workflow)) return
    followup.value = null; note.value = ''; missing.value = false; tooLong.value = false
  })
  watch(note, () => { missing.value = false; tooLong.value = false })

  async function focusNote() { await nextTick(); document.getElementById('guard-triage-note')?.focus() }
  function startFollowup(action: 'reopen' | 'release') {
    followup.value = action; note.value = ''; missing.value = false; void focusNote()
  }

  /** 校验并提交；返回是否已处置成功。缺少必填说明时聚焦说明输入框。 */
  async function run(selected: GuardTriageChoice) {
    const value = record(), { action, conclusion = 'noAction' } = selected
    if (!value || !current() || busy.value || needsCheck.value || !choices.value.some(item => item.key === selected.key)) return false
    const reason = dispositionReason(action, conclusion, note.value, pendingReview.value)
    if (reasonRequired(action, pendingReview.value) && !note.value.trim()) { missing.value = true; await focusNote(); return false }
    if (reasonTooLong(reason)) { tooLong.value = true; return false }
    const { eventRequestId, revision, restriction } = value.workflow
    running.value = selected.key
    const ok = await submit([{ requestId: eventRequestId, revision, lockId: restriction?.lockId, lockRevision: restriction?.revision }], action, reason)
    running.value = null
    return ok
  }
  return reactive({ busy, error, needsCheck, note, missing, running, linked, pendingReview, processed, canRelease, choices, startFollowup, hint, placeholder, message, run })
}
export type GuardTriage = ReturnType<typeof useGuardTriage>
