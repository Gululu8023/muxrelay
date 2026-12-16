<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue'
import { UButton, UDialog, UField, UNotice, USegmented } from '@/ui'
import type { GuardDispositionAction, GuardDispositionTarget } from '@/api/modules/guard'
import { formatNumber, t } from '@/i18n'
import { actionLabel } from './state'
import BatchSummary from '@/patterns/BatchSummary.vue'
import { conclusionOptions, dispositionReason, reasonRequired, reasonTooLong, useGuardDisposition } from './useGuardDisposition'
import type { GuardConclusion } from './useGuardDisposition'

/**
 * 批量核查与画像页解除限制使用的弹窗；单条记录在详情底栏直接处置。
 * 正文顺序固定：风险警告（仅解除限制）→ 所选事件摘要 → 表单。一般说明并入标题下的描述，不在正文中间插提示条。
 * followup：对无需核查的记录首次入队（reopen），标题与说明按“稍后跟进”展示，而非“退回待核查”。
 * outcomes：所选记录的审查处置，用于摘要按处置分组计数；事件 ID 默认折叠。
 */
const props = defineProps<{ targets: GuardDispositionTarget[], action: GuardDispositionAction, context?: string, followup?: boolean, outcomes?: (string | null)[], snapshot: object | undefined, pending: boolean, checkError: string }>()
const emit = defineEmits<{ close: [], saved: [], check: [], busy: [value: boolean] }>()
const { busy, error, needsCheck, submit, reset } = useGuardDisposition()
const opened = shallowRef(props.snapshot), checking = ref(false)
const stale = computed(() => needsCheck.value || !!props.checkError || opened.value !== props.snapshot)
const note = ref(''), conclusion = ref<GuardConclusion>('noAction'), missing = ref(false)
const title = computed(() => t(props.followup ? 'guardWorkflow.joinQueue' : 'guardWorkflow.actions.' + props.action))
const description = computed(() => [t('guardWorkflow.selectedEvents', { count: props.targets.length }), props.followup ? t('guardWorkflow.followupBrief') : ''].filter(Boolean).join(' · '))
const groups = computed(() => {
  const counts = new Map<string, number>()
  for (const value of props.outcomes ?? []) { const label = actionLabel(value); counts.set(label, (counts.get(label) ?? 0) + 1) }
  return [...counts].map(([label, count]) => ({ key: label, label, count }))
})
const items = computed(() => props.targets.map((target, index) => ({ id: target.requestId, label: target.requestId, outcome: props.outcomes?.[index] })))
const options = computed(() => conclusionOptions.map(value => ({ value, label: t('guardWorkflow.' + value), title: t('guardWorkflow.conclusionHints.' + value) })))
const required = computed(() => reasonRequired(props.action))
const reason = computed(() => dispositionReason(props.action, conclusion.value, note.value))
const tooLong = computed(() => reasonTooLong(reason.value))
// 与详情底栏一致：按钮始终可点，提交时才校验，缺少必填说明时标红并提示。
const fieldError = computed(() => missing.value ? t('guardWorkflow.reasonRequired') : tooLong.value ? t('guardWorkflow.reasonTooLong') : undefined)
watch(() => JSON.stringify([props.targets, props.action]), () => { reset(); opened.value = props.snapshot; checking.value = false; note.value = ''; conclusion.value = 'noAction'; missing.value = false })
watch(note, () => { missing.value = false })
watch(busy, value => emit('busy', value))
// refresh 只触发加载。核对必须等本次列表返回新快照，再关闭旧弹窗，按新状态和版本重新选择。
let previous: object | undefined
function check() {
  if (busy.value || props.pending || checking.value) return
  previous = props.snapshot; checking.value = true; emit('check')
}
watch(() => props.pending, pending => {
  if (pending || !checking.value) return
  checking.value = false
  if (!props.checkError && props.snapshot && props.snapshot !== previous) emit('close')
})
function close() {
  if (busy.value) return
  if (needsCheck.value && !checking.value) emit('check')
  emit('close')
}
async function save() {
  if (stale.value || props.pending || checking.value) return
  if (required.value && !note.value.trim()) { missing.value = true; return }
  if (tooLong.value) return
  if (await submit(props.targets, props.action, reason.value)) emit('saved')
}
</script>
<template>
  <UDialog :open="targets.length > 0" :title="title" :description="description" size="sm" @close="close">
    <div class="gd">
      <UNotice v-if="action === 'release'" tone="warn">{{ t('guardWorkflow.hints.release') }}</UNotice>
      <BatchSummary :title="context || t('guardWorkflow.eventCount', { count: formatNumber(targets.length) })" :groups="context ? [] : groups" :items="items"><template #item="{ item }"><span class="mono gd__id">{{ item.label }}</span></template><template v-if="outcomes" #meta="{ item }">{{ actionLabel(item.outcome) }}</template></BatchSummary>
      <UField v-if="action === 'resolve'" :label="t('guardWorkflow.conclusion')"><USegmented v-model="conclusion" :options="options" :aria-label="t('guardWorkflow.conclusion')" :disabled="busy || stale || pending" class="gd__conclusion" /></UField>
      <UField :label="t('guardWorkflow.reason')" :required="required" :error="fieldError"><textarea v-model="note" rows="3" maxlength="1000" class="gd__reason" :class="{ 'is-invalid': !!fieldError }" :aria-invalid="!!fieldError" :disabled="busy || stale || pending" :aria-label="t('guardWorkflow.reason')" :placeholder="t(required ? 'guardWorkflow.reasonRequiredHint' : 'guardWorkflow.reasonOptionalHint')" /></UField>
      <UNotice v-if="stale" tone="danger">{{ checkError || error || t('console.conflict') }}</UNotice>
    </div>
    <template #footer><UButton :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton><UButton v-if="stale" :loading="pending || checking" :disabled="busy" @click="check">{{ t('guardWorkflow.checkLatest') }}</UButton><UButton v-else :variant="action === 'release' ? 'danger' : 'primary'" :loading="busy" :disabled="pending" @click="save">{{ title }}</UButton></template>
  </UDialog>
</template>
<style scoped>
.gd { display: grid; gap: var(--space-4); }
/* 结论占满宽度，三段等分，与下方说明框左右对齐 */
.gd__conclusion { display: flex; width: 100%; }
.gd__id { overflow: hidden; text-overflow: ellipsis; font-size: var(--text-xs); }
.gd__conclusion :deep(.u-seg__item) { flex: 1; justify-content: center; }
/* 与 UInput 同一套边框与聚焦样式，只允许上下拉伸 */
.gd__reason { width: 100%; resize: vertical; padding: var(--space-2) var(--space-3); border: 1px solid var(--line-strong); border-radius: var(--radius-md); color: var(--text); background: var(--surface); font: inherit; outline: 0; transition: border-color var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease); }
.gd__reason:focus { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
.gd__reason::placeholder { color: var(--text-3); }
.gd__reason.is-invalid { border-color: var(--danger); }
</style>
