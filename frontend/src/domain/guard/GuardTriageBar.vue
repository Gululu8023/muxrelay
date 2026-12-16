<script setup lang="ts">
import { UButton } from '@/ui'
import type { GuardDispositionAction } from '@/api/modules/guard'
import { t } from '@/i18n'
import type { GuardTriage } from './useGuardTriage'

/**
 * 审查记录详情底栏：只放按钮，结论与说明在正文的“人工核查”分区填写；无可用动作时左侧显示原因。
 * 按钮统一最小宽度，文案长短不同时仍保持整齐。
 */
const props = defineProps<{ triage: GuardTriage, eventRequestId: string, loading?: boolean, stale?: boolean }>()
const emit = defineEmits<{ close: [], saved: [], check: [], openEvent: [id: string] }>()
const variant = (action: GuardDispositionAction, index: number) => action === 'release' ? 'danger' : index === props.triage.actions.length - 1 && action !== 'reopen' ? 'primary' : 'secondary'
const queueing = (action: GuardDispositionAction) => props.triage.firstQueue && action === 'reopen'
async function run(action: GuardDispositionAction) { if (await props.triage.run(action)) emit('saved') }
</script>
<template>
  <div class="gtb">
    <span v-if="!triage.actions.length" class="gtb__hint">{{ triage.hint }}</span>
    <div class="gtb__actions">
      <UButton :disabled="triage.busy" @click="emit('close')">{{ t('console.close') }}</UButton>
      <UButton v-if="triage.needsCheck || stale" variant="primary" :loading="loading" @click="emit('check')">{{ t('guardWorkflow.checkLatest') }}</UButton>
      <UButton v-else-if="triage.linked" variant="primary" :disabled="loading" @click="emit('openEvent', eventRequestId)">{{ t('guardWorkflow.viewTrigger') }}</UButton>
      <template v-else>
        <UButton v-for="(action, index) in triage.actions" :key="action" :variant="variant(action, index)" :title="t(queueing(action) ? 'guardWorkflow.followupHint' : 'guardWorkflow.hints.' + action)" :loading="triage.running === action" :disabled="triage.busy || loading" @click="run(action)">{{ t(queueing(action) ? 'guardWorkflow.joinQueue' : 'guardWorkflow.actions.' + action) }}</UButton>
      </template>
    </div>
  </div>
</template>
<style scoped>
.gtb { flex: 1; min-width: 0; display: flex; align-items: center; gap: var(--space-4); }
.gtb__hint { min-width: 0; color: var(--text-2); font-size: var(--text-sm); }
.gtb__actions { display: flex; gap: var(--space-2); margin-left: auto; }
.gtb__actions > .u-btn { min-width: 96px; }
</style>
