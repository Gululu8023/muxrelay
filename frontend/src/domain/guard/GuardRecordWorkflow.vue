<script setup lang="ts">
import { computed } from 'vue'
import { UNotice } from '@/ui'
import type { GuardRecord } from '@/api/modules/guard'
import { formatDate, t } from '@/i18n'
import PanelSection from '@/patterns/PanelSection.vue'
import DetailList from '@/patterns/DetailList.vue'
import { queueReason, remainingLabel, restrictionState } from './state'

/**
 * 详情顶部的事件信息展示纳入原因、限制详情与最近一次处置。
 * 处置状态、限制状态和后续拦截在摘要条展示，限制未生效时才在详情前补充其状态。
 */
const props = defineProps<{ record: GuardRecord, paused: boolean, now: number }>()
const workflow = computed(() => props.record.workflow)
const restriction = computed(() => workflow.value.restriction)
const state = computed(() => restrictionState(restriction.value, props.paused, props.now))
// 历史手动纳入和重新处置共用 reopen，只有第一版的说明属于纳入原因。
const source = computed(() => queueReason(props.record))
const reopenNote = computed(() => workflow.value.conclusion === 'reopen' && workflow.value.eventRequestId === props.record.requestId ? workflow.value.reason : null)
const manualEntry = computed(() => source.value?.manual && workflow.value.revision === 1)
const reason = computed(() => {
  if (manualEntry.value && reopenNote.value) return t('guardWorkflow.queueReasons.manualWithNote', { note: reopenNote.value })
  return source.value?.label ?? t('guardWorkflow.notRequiredHint')
})
const rows = computed(() => [
  { key: 'reason', label: t('guardWorkflow.queueReasonTitle') },
  ...(restriction.value ? [{ key: 'restriction', label: t('guardWorkflow.restrictionDetail') }] : []),
  ...(workflow.value.handledAt ? [{ key: 'handled', label: t('guardWorkflow.lastHandled') }] : []),
  ...(reopenNote.value && !manualEntry.value ? [{ key: 'conclusion', label: t('guardWorkflow.reopenNote') }] : []),
  ...(workflow.value.conclusion !== 'reopen' && workflow.value.reason ? [{ key: 'conclusion', label: t(workflow.value.conclusion === 'resolve' ? 'guardWorkflow.conclusion' : 'guardWorkflow.reason') }] : []),
])
</script>
<template>
  <PanelSection :title="t('guardWorkflow.title')">
    <UNotice v-if="record.assessment && workflow.status === 'pending'" tone="info">{{ t('guardWorkflow.evidenceLimit') }}</UNotice>
    <DetailList :items="rows">
      <template #default="{ item }">
        <span v-if="item.key === 'reason'" class="gw__text">{{ reason }}</span>
        <span v-else-if="item.key === 'restriction' && restriction" class="gw__text"><template v-if="state !== 'active'">{{ t('guardWorkflow.restrictions.' + state) }} · </template>{{ t('guardWorkflow.restrictionSummary', { scope: t('guardWorkflow.scopes.' + restriction.scope), until: formatDate(restriction.expiresAt), trigger: t('guardWorkflow.triggers.' + restriction.reasonCode) }) }}<template v-if="state === 'active'">{{ t('guardWorkflow.remainingSuffix', { remaining: remainingLabel(restriction.expiresAt, now) }) }}</template></span>
        <span v-else-if="item.key === 'handled' && workflow.handledAt" class="gw__text">{{ t('guardWorkflow.handledSummary', { action: t('guardWorkflow.history.' + workflow.conclusion), actor: workflow.actor ?? '—', time: formatDate(workflow.handledAt) }) }}</span>
        <span v-else-if="item.key === 'conclusion'" class="gw__text">{{ workflow.reason }}</span>
      </template>
    </DetailList>
    <UNotice v-if="state === 'paused'" tone="info" class="gw__notice">{{ t('guardWorkflow.pausedHint') }}</UNotice>
  </PanelSection>
</template>
<style scoped>
.gw__text { overflow-wrap: anywhere; }
.gw__notice { margin-top: var(--space-3); }
</style>
