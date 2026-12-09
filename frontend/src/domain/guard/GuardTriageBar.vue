<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { UButton, UInput, USelect } from '@/ui'
import type { GuardDispositionAction, GuardRecord } from '@/api/modules/guard'
import { t } from '@/i18n'
import { canQueueGuardRecord } from './state'
import { dispositionReason, reasonRequired, reasonTooLong, useGuardDisposition } from './useGuardDisposition'

/**
 * 审查记录详情底栏：位置与结构在所有状态下保持一致，左侧填写说明，右侧直接执行动作。
 * 只有原始触发事件可处置；被已有限制拦下的后续请求没有自身证据，只提供跳转到原始事件。
 */
const props = defineProps<{ record: GuardRecord, restrictionState?: string, loading?: boolean }>()
const emit = defineEmits<{ close: [], saved: [], check: [], busy: [value: boolean], openEvent: [id: string] }>()
const { busy, error, needsCheck, submit, reset } = useGuardDisposition()
const note = ref(''), conclusion = ref('noAction'), invalid = ref(''), running = ref<GuardDispositionAction | null>(null)
const workflow = computed(() => props.record.workflow)
const linked = computed(() => workflow.value.eventRequestId !== props.record.requestId)
const active = computed(() => props.restrictionState === 'active')
// 按钮从次要到主要排列；有效限制下保留是稳妥默认，解除以危险样式区分。
const actions = computed<GuardDispositionAction[]>(() => {
  if (linked.value) return []
  if (!workflow.value.needsReview) return canQueueGuardRecord(props.record) ? ['reopen'] : []
  if (workflow.value.status === 'pending') return active.value ? ['release', 'keep'] : ['resolve']
  return active.value ? ['reopen', 'release'] : ['reopen']
})
const hint = computed(() => linked.value ? t('guardWorkflow.linkedHint') : t('guardWorkflow.notRequiredHint'))
const firstQueue = computed(() => workflow.value.status === 'not_required')
const message = computed(() => invalid.value || error.value)
const variant = (action: GuardDispositionAction, index: number) => action === 'release' ? 'danger' : index === actions.value.length - 1 && action !== 'reopen' ? 'primary' : 'secondary'
watch(() => JSON.stringify([workflow.value, actions.value]), () => { reset(); note.value = ''; conclusion.value = 'noAction'; invalid.value = '' })
watch(note, () => { invalid.value = '' })
watch(busy, value => emit('busy', value))
async function run(action: GuardDispositionAction) {
  const reason = dispositionReason(action, conclusion.value, note.value)
  if (reasonRequired(action) && !note.value.trim()) { invalid.value = t('guardWorkflow.reasonRequired'); await nextTick(); document.getElementById('guard-triage-note')?.focus(); return }
  if (reasonTooLong(reason)) { invalid.value = t('guardWorkflow.reasonTooLong'); return }
  const restriction = workflow.value.restriction
  running.value = action
  const ok = await submit([{ requestId: workflow.value.eventRequestId, revision: workflow.value.revision, lockId: restriction?.lockId, lockRevision: restriction?.revision }], action, reason)
  running.value = null
  if (ok) emit('saved')
}
// 重新读取最新状态；若状态未变，清除未知结果标记后允许再次提交。
function check() { reset(); emit('check') }
</script>
<template>
  <div class="gtb">
    <div class="gtb__main">
      <template v-if="actions.length">
        <div class="gtb__inputs">
          <USelect v-if="actions.includes('resolve')" v-model="conclusion" class="gtb__conclusion" :options="['noAction', 'actionTaken'].map(value => ({ value, label: t('guardWorkflow.' + value) }))" :aria-label="t('guardWorkflow.conclusion')" :disabled="busy || needsCheck" />
          <UInput id="guard-triage-note" v-model="note" class="gtb__note" maxlength="1000" :placeholder="t(firstQueue ? 'guardWorkflow.queueReason' : 'guardWorkflow.reasonPlaceholder')" :aria-label="t('guardWorkflow.reason')" :disabled="busy || needsCheck" />
        </div>
        <small v-if="message" class="gtb__error" role="alert">{{ message }}</small>
      </template>
      <span v-else class="gtb__hint">{{ hint }}</span>
    </div>
    <div class="gtb__actions">
      <UButton :disabled="busy" @click="emit('close')">{{ t('console.close') }}</UButton>
      <UButton v-if="needsCheck" variant="primary" @click="check">{{ t('guardWorkflow.checkLatest') }}</UButton>
      <UButton v-else-if="linked" variant="primary" :disabled="loading" @click="emit('openEvent', workflow.eventRequestId)">{{ t('guardWorkflow.viewTrigger') }}</UButton>
      <template v-else>
        <UButton v-for="(action, index) in actions" :key="action" :variant="variant(action, index)" :title="t('guardWorkflow.hints.' + action)" :loading="running === action" :disabled="busy || loading" @click="run(action)">{{ t(firstQueue && action === 'reopen' ? 'guardWorkflow.joinQueue' : 'guardWorkflow.actions.' + action) }}</UButton>
      </template>
    </div>
  </div>
</template>
<style scoped>
.gtb { flex: 1; min-width: 0; display: flex; align-items: center; flex-wrap: wrap; gap: var(--space-2) var(--space-4); }
.gtb__main { flex: 1 1 320px; min-width: 0; display: grid; gap: 4px; }
.gtb__inputs { display: flex; gap: var(--space-2); }
.gtb__conclusion { flex: none; width: 160px; }
.gtb__note { flex: 1; min-width: 0; }
.gtb__error { color: var(--danger); font-size: var(--text-xs); }
.gtb__hint { color: var(--text-2); font-size: var(--text-sm); }
.gtb__actions { display: flex; gap: var(--space-2); margin-left: auto; }
</style>
