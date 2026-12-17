<script setup lang="ts">
import { computed } from 'vue'
import { UButton, UInput } from '@/ui'
import { t } from '@/i18n'
import type { GuardTriage, GuardTriageChoice } from './useGuardTriage'

/**
 * 审查记录详情底栏：左侧填写说明，右侧按钮直接提交带结论的处置；无可用动作时左侧显示原因。
 * 按钮只写结论，处置对限制的影响放在悬停说明里。按钮统一最小宽度，宽度不足时说明与按钮各占一行。
 */
const props = defineProps<{ triage: GuardTriage, eventRequestId: string, loading?: boolean }>()
const emit = defineEmits<{ close: [], saved: [], check: [], openEvent: [id: string] }>()
// 确认误报与解除限制为危险操作，确认违规、保留限制和重新处置的提交为主操作。
const variant = ({ action, conclusion }: GuardTriageChoice) => action === 'release' || conclusion === 'falsePositive' ? 'danger' : action === 'keep' || action === 'reopen' || conclusion === 'violation' ? 'primary' : 'secondary'
// 已处置且没有生效中的限制时无事可做，关闭作为主按钮放在最右；重新处置只是纠错入口，保持普通样式。
const closeIsPrimary = computed(() => props.triage.processed && !props.triage.choices.length && !props.triage.canRelease && !props.triage.needsCheck)
function label({ action, conclusion }: GuardTriageChoice) {
  if (action === 'reopen') return t('guardWorkflow.actions.reopen')
  if (action === 'release') return t(props.triage.pendingReview ? 'guardWorkflow.falsePositive' : 'guardWorkflow.actions.release')
  if (action === 'keep') return t('guardWorkflow.violation')
  return t('guardWorkflow.' + conclusion)
}
function hint({ action, conclusion }: GuardTriageChoice) {
  if (action === 'release' && props.triage.pendingReview) return t('guardWorkflow.confirmReleaseHint')
  if (action === 'resolve') return t('guardWorkflow.conclusionHints.' + conclusion)
  return t('guardWorkflow.hints.' + action)
}
const disabled = computed(() => props.loading || props.triage.busy || props.triage.needsCheck)
const fieldError = computed(() => props.triage.message || (props.triage.missing ? t('guardWorkflow.reasonRequired') : ''))
async function run(choice: GuardTriageChoice) { if (await props.triage.run(choice)) emit('saved') }
</script>
<template>
  <div class="gtb">
    <div v-if="triage.choices.length" class="gtb__main">
      <UInput id="guard-triage-note" v-model="triage.note" :class="{ 'is-invalid': triage.missing }" :aria-label="t('guardWorkflow.reason')" :aria-invalid="triage.missing" maxlength="1000" :placeholder="triage.placeholder" :disabled="disabled" />
      <small v-if="fieldError" class="gtb__error" role="alert">{{ fieldError }}</small>
    </div>
    <span v-else-if="triage.hint && !triage.needsCheck" class="gtb__hint">{{ triage.hint }}</span>
    <div class="gtb__actions">
      <UButton v-if="!closeIsPrimary" :disabled="triage.busy" @click="emit('close')">{{ t(triage.pendingReview && !triage.needsCheck ? 'guardWorkflow.defer' : 'console.close') }}</UButton>
      <UButton v-if="triage.needsCheck" variant="primary" :disabled="loading" @click="emit('check')">{{ t('guardWorkflow.checkLatest') }}</UButton>
      <UButton v-else-if="triage.linked" variant="primary" :disabled="loading" @click="emit('openEvent', eventRequestId)">{{ t('guardWorkflow.viewTrigger') }}</UButton>
      <template v-else-if="triage.processed && !triage.choices.length">
        <UButton variant="secondary" :disabled="loading" :title="t('guardWorkflow.hints.reopen')" @click="triage.startFollowup('reopen')">{{ t('guardWorkflow.reopenEvent') }}</UButton>
        <UButton v-if="triage.canRelease" variant="danger" :disabled="loading" :title="t('guardWorkflow.hints.release')" @click="triage.startFollowup('release')">{{ t('guardWorkflow.actions.release') }}</UButton>
        <UButton v-if="closeIsPrimary" variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton>
      </template>
      <template v-else>
        <UButton v-for="choice in triage.choices" :key="choice.key" :variant="variant(choice)" :title="hint(choice)" :loading="triage.running === choice.key" :disabled="triage.busy || loading" @click="run(choice)">{{ label(choice) }}</UButton>
      </template>
    </div>
  </div>
</template>
<style scoped>
.gtb { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; align-items: flex-start; gap: var(--space-2) var(--space-4); }
.gtb__main { flex: 1 1 260px; min-width: 0; display: grid; gap: 4px; }
.gtb__main :deep(.u-input.is-invalid) { border-color: var(--danger); }
.gtb__error { color: var(--danger); font-size: var(--text-xs); }
.gtb__hint { flex: 1 1 220px; min-width: 0; align-self: center; color: var(--text-2); font-size: var(--text-sm); }
.gtb__actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: var(--space-2); margin-left: auto; }
.gtb__actions > .u-btn { min-width: 96px; }
</style>
