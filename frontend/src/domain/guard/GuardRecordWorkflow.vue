<script setup lang="ts">
import { computed } from 'vue'
import { UNotice } from '@/ui'
import type { GuardRecord } from '@/api/modules/guard'
import { formatDate, t } from '@/i18n'
import PanelSection from '@/patterns/PanelSection.vue'
import DetailList from '@/patterns/DetailList.vue'
import { queueReasonLabel, remainingLabel, restrictionState } from './state'

/**
 * 详情顶部的核查信息：为什么纳入核查、限制详情与最近一次处置，均用“标签：值”的书面表述。
 * 状态类数值（核查状态、限制状态、后续拦截）在摘要条展示，这里不重复；处置动作在底栏。
 */
const props = defineProps<{ record: GuardRecord, paused: boolean, now: number }>()
const workflow = computed(() => props.record.workflow)
const restriction = computed(() => workflow.value.restriction)
const state = computed(() => restrictionState(restriction.value, props.paused, props.now))
// 管理员手动纳入时，原因来自最近一次退回待处理的说明；其余原因由审查事实推出。
const reason = computed(() => {
  const base = queueReasonLabel(props.record) ?? t('guardWorkflow.notRequiredHint')
  return workflow.value.conclusion === 'reopen' && workflow.value.reason && workflow.value.eventRequestId === props.record.requestId ? t('guardWorkflow.queueReasons.manualWithNote', { note: workflow.value.reason }) : base
})
const rows = computed(() => [
  { key: 'reason', label: t('guardWorkflow.queueReasonTitle') },
  ...(restriction.value ? [{ key: 'restriction', label: t('guardWorkflow.restrictionDetail') }] : []),
  ...(workflow.value.handledAt ? [{ key: 'handled', label: t('guardWorkflow.lastHandled') }] : []),
])
</script>
<template>
  <PanelSection :title="t('guardWorkflow.title')">
    <DetailList :items="rows">
      <template #default="{ item }">
        <span v-if="item.key === 'reason'" class="gw__text">{{ reason }}</span>
        <span v-else-if="item.key === 'restriction' && restriction" class="gw__text">{{ t('guardWorkflow.restrictionSummary', { state: t('guardWorkflow.restrictions.' + state), scope: t('guardWorkflow.scopes.' + restriction.scope), until: formatDate(restriction.expiresAt), trigger: t('guardWorkflow.triggers.' + restriction.reasonCode) }) }}<template v-if="state === 'active'">{{ t('guardWorkflow.remainingSuffix', { remaining: remainingLabel(restriction.expiresAt, now) }) }}</template></span>
        <span v-else-if="item.key === 'handled' && workflow.handledAt" class="gw__text">{{ t('guardWorkflow.handledSummary', { action: t('guardWorkflow.history.' + workflow.conclusion), actor: workflow.actor ?? '—', time: formatDate(workflow.handledAt) }) }}</span>
      </template>
    </DetailList>
    <UNotice v-if="state === 'paused'" tone="info" class="gw__notice">{{ t('guardWorkflow.pausedHint') }}</UNotice>
  </PanelSection>
</template>
<style scoped>
.gw__text { overflow-wrap: anywhere; }
.gw__notice { margin-top: var(--space-3); }
</style>
