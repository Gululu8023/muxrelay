<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UDialog, UField, UNotice, USelect } from '@/ui'
import type { GuardDispositionAction, GuardDispositionTarget } from '@/api/modules/guard'
import { t } from '@/i18n'
import { dispositionReason, reasonRequired, reasonTooLong, useGuardDisposition } from './useGuardDisposition'

/** 批量核查与画像页解除限制使用的弹窗；单条记录在详情底栏直接处置。 */
const props = defineProps<{ targets: GuardDispositionTarget[], action: GuardDispositionAction, context?: string }>()
const emit = defineEmits<{ close: [], saved: [], check: [], busy: [value: boolean] }>()
const { busy, error, needsCheck, submit, reset } = useGuardDisposition()
const note = ref(''), conclusion = ref('noAction')
const required = computed(() => reasonRequired(props.action))
const reason = computed(() => dispositionReason(props.action, conclusion.value, note.value))
const tooLong = computed(() => reasonTooLong(reason.value))
watch(() => JSON.stringify([props.targets, props.action]), () => { reset(); note.value = ''; conclusion.value = 'noAction' })
watch(busy, value => emit('busy', value))
async function save() {
  if (tooLong.value || required.value && !note.value.trim()) return
  if (await submit(props.targets, props.action, reason.value)) emit('saved')
}
</script>
<template>
  <UDialog :open="targets.length > 0" :title="t('guardWorkflow.actions.' + action)" :description="t('guardWorkflow.selectedEvents', { count: targets.length })" size="sm" @close="!busy && emit('close')">
    <p v-if="context">{{ context }}</p><ul class="gd__targets mono"><li v-for="target in targets" :key="target.requestId">{{ target.requestId }}</li></ul>
    <UNotice :tone="action === 'release' ? 'warn' : 'info'">{{ t('guardWorkflow.hints.' + action) }}</UNotice>
    <UField v-if="action === 'resolve'" :label="t('guardWorkflow.conclusion')"><USelect v-model="conclusion" :options="['noAction', 'actionTaken'].map(value => ({ value, label: t('guardWorkflow.' + value) }))" :aria-label="t('guardWorkflow.conclusion')" :disabled="busy || needsCheck" /></UField>
    <UField :label="t('guardWorkflow.reason')" :required="required" :error="tooLong ? t('guardWorkflow.reasonTooLong') : undefined"><textarea v-model="note" rows="3" maxlength="1000" class="gd__reason" :disabled="busy || needsCheck" :aria-label="t('guardWorkflow.reason')" :placeholder="t('guardWorkflow.reasonHint')" /></UField>
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <template #footer><UButton :disabled="busy" @click="emit('close')">{{ t('console.cancel') }}</UButton><UButton v-if="needsCheck" @click="emit('check')">{{ t('guardWorkflow.checkLatest') }}</UButton><UButton v-else :variant="action === 'release' ? 'danger' : 'primary'" :loading="busy" :disabled="tooLong || required && !note.trim()" @click="save">{{ t('guardWorkflow.actions.' + action) }}</UButton></template>
  </UDialog>
</template>
<style scoped>
.gd__reason { width: 100%; resize: vertical; padding: var(--space-2) var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); color: var(--text); background: var(--surface); font: inherit; }
.gd__targets { max-height: 140px; overflow: auto; padding-left: var(--space-4); font-size: var(--text-sm); overflow-wrap: anywhere; }
</style>
