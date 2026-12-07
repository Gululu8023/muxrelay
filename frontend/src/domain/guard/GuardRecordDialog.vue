<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UNotice, UTabs, UValue } from '@/ui'
import { getGuardRecord } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, t } from '@/i18n'
import { actionLabel, actionTone, guardResultLabel, upstreamPolicyLabel } from './state'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import DetailList from '@/patterns/DetailList.vue'
import PanelSection from '@/patterns/PanelSection.vue'
import RecordDialog from '@/patterns/RecordDialog.vue'
import RecordStats from '@/patterns/RecordStats.vue'
const props = defineProps<{ requestId: string | null, index: number, total: number, navigationLoading?: boolean, navigationError?: string }>()
const emit = defineEmits<{ close: [], prev: [], next: [], retryNavigation: [] }>()
const { data: row, loading, error, refresh } = useRemoteData(signal => props.requestId ? getGuardRecord(props.requestId, { signal, silent: true }) : Promise.resolve(null))
const assessment = computed(() => row.value?.assessment)
// 详情分页：概览 / 命中规则 / 版本；翻条时保留当前标签，重新打开回到概览。
const tab = ref<'overview' | 'hits' | 'versions'>('overview')
watch(() => !!props.requestId, open => { if (open) tab.value = 'overview' })
const tabs = computed(() => [
  { value: 'overview' as const, label: t('console.guard.detailTabs.overview') },
  { value: 'hits' as const, label: t('console.guard.hits'), count: assessment.value ? assessment.value.hits.length + assessment.value.omittedHits : undefined },
  { value: 'versions' as const, label: t('console.guard.detailTabs.versions') },
])
// 摘要条：模式、拟处置、决策得分与两段耗时；无评估时为空，不补造。
const stats = computed(() => assessment.value ? [
  { label: t('console.guard.fields.mode'), value: t('console.guard.mode.' + assessment.value.mode) },
  { label: t('console.guard.wouldAction'), value: actionLabel(assessment.value.wouldAction) },
  { label: t('console.guard.score'), value: formatNumber(assessment.value.decisionScore) },
  { label: t('console.guard.localMs'), value: formatNumber(assessment.value.localMs) + ' ms' },
  { label: t('console.guard.totalMs'), value: formatNumber(assessment.value.totalMs) + ' ms' },
] : [])
const versions = computed(() => assessment.value ? [
  { label: t('console.guard.policyVersion'), value: assessment.value.policyVersion },
  { label: t('console.guard.rulesVersion'), value: assessment.value.rulesVersion },
  { label: t('console.guard.normalizationVersion'), value: assessment.value.normalizationVersion },
] : [])
const subtitle = computed(() => row.value ? [formatDate(row.value.startedAt), row.value.model].filter(Boolean).join(' · ') : '')
</script>
<template>
  <RecordDialog :open="!!requestId" :title="requestId ?? ''" :subtitle="subtitle" :index="index" :total="total" :busy="navigationLoading" @close="emit('close')" @prev="emit('prev')" @next="emit('next')">
    <template #status><StatusText v-if="row" :tone="actionTone[assessment?.action ?? 'missing']">{{ actionLabel(assessment?.action) }}</StatusText></template>
    <template #summary><RecordStats v-if="assessment" :items="stats" /></template>
    <template #tabs><UTabs v-if="row" v-model="tab" :items="tabs" /></template>
    <template #main>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="error" tone="danger">{{ error }}</UNotice><UButton v-if="!row" :loading="loading" @click="refresh">{{ t('console.retry') }}</UButton>
      <template v-if="row">
        <!-- 概览：结论提示置顶；请求信息与审查结果左右两列 -->
        <template v-if="tab === 'overview'">
          <UNotice v-if="!assessment" tone="warn">{{ t('console.guard.missingHint') }}</UNotice>
          <UNotice v-if="assessment?.mode === 'observe' && assessment.wouldAction !== 'allow'" tone="warn">{{ t('console.guard.observedHint', { action: actionLabel(assessment.wouldAction) }) }}</UNotice>
          <UNotice v-else-if="assessment?.action === 'coverage_error'" tone="warn">{{ t('console.guard.vbd272008ee') }}</UNotice>
          <UNotice v-else-if="assessment?.action === 'unavailable'" tone="info">{{ t('console.guard.v11e3f6b3fb') }}</UNotice>
          <div class="gr__cols">
            <PanelSection :title="t('console.guard.ruleFields.source')"><DetailList :items="[{ label: t('console.guard.key') }, { label: t('console.guard.vd6b4fa901e') }]"><template #default="{ index: i }"><CopyText v-if="i === 0" :text="row.clientKeyName ?? row.clientKeyId" /><template v-else><ProviderMark :provider="row.protocol ?? 'unknown'" /><span class="mono faint">{{ row.model ?? '—' }}</span></template></template></DetailList></PanelSection>
            <PanelSection v-if="assessment" :title="t('console.guard.run')">
              <DetailList :items="[{ label: t('console.guard.coverageLabel') }, { label: t('console.guard.reason') }]"><template #default="{ index: i }"><UValue :value="i === 0 ? t('console.guard.coverage.' + assessment.coverage) : assessment.reasonCode" /></template></DetailList>
              <div class="gr__review"><span class="faint">{{ t('console.guard.v1c95bd5df8') }}</span><UValue :value="assessment?.review ? guardResultLabel(assessment.review.result) + (assessment.review.confidenceBps === null ? '' : ' · ' + formatNumber(assessment.review.confidenceBps / 100) + '%') : null" :unknown-hint="t('console.guard.noReview')" /></div>
            </PanelSection>
          </div>
          <template v-if="assessment"><PanelSection v-if="assessment.upstreamPolicy" :title="t('console.guard.upstreamPolicy')"><DetailList :items="[{ label: t('console.guard.va384adb595') }, { label: t('console.guard.groups.lock') }]"><template #default="{ index: i }"><span v-if="i === 0" class="mono">{{ upstreamPolicyLabel(assessment.upstreamPolicy.code) }}</span><StatusText v-else :tone="assessment.upstreamPolicy.lockApplied ? 'warn' : 'neutral'">{{ t(assessment.upstreamPolicy.lockApplied ? 'console.guard.lockApplied' : 'console.guard.lockNotApplied') }}</StatusText></template></DetailList></PanelSection></template>
        </template>
        <!-- 命中规则：完整列表，省略数量在末尾说明 -->
        <PanelSection v-else-if="tab === 'hits'" :title="t('console.guard.hits')">
          <template v-if="assessment"><p v-if="!assessment.hits.length" class="faint gr__hint">{{ t('console.guard.vafdf9f6481') }}</p><ul v-else class="gr__hits"><li v-for="(hit, i) in assessment.hits" :key="i"><b>{{ hit.ruleId }}</b><span class="mono faint">{{ hit.category }} · {{ t('console.guard.origin.' + hit.origin) }}</span><span class="gr__w mono">{{ t('console.guard.ruleFields.weight') }} {{ hit.weight }} / {{ hit.effectiveWeight }}</span></li></ul><p v-if="assessment.omittedHits" class="faint gr__hint">{{ t('console.guard.omittedHits', { count: assessment.omittedHits }) }}</p></template>
          <p v-else class="faint gr__hint">{{ t('console.guard.missingHint') }}</p>
        </PanelSection>
        <!-- 版本：评估时使用的策略、规则与规范化版本，排查复现用 -->
        <div v-else class="gr__versions">
          <DetailList v-if="assessment" :items="versions"><template #default="{ index: i }"><CopyText v-if="versions[i]?.value" :text="String(versions[i]!.value)" /><UValue v-else :value="null" /></template></DetailList>
          <p v-else class="faint gr__hint">{{ t('console.guard.missingHint') }}</p>
        </div>
      </template>
    </template>
  </RecordDialog>
</template>
<style scoped>
.gr__hint { font-size: var(--text-sm); }
.gr__cols { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-6); align-items: start; }
@container (max-width: 720px) { .gr__cols { grid-template-columns: minmax(0, 1fr); } }
.gr__versions { max-width: 640px; }
.gr__hits { margin: 0; padding: 0; list-style: none; }
.gr__hits li { display: grid; grid-template-columns: 1fr auto; gap: 2px var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.gr__hits .faint { grid-column: 1; font-size: var(--text-xs); }
.gr__w { grid-row: 1 / 3; grid-column: 2; align-self: center; color: var(--text-2); }
.gr__review { display: flex; gap: var(--space-3); font-size: var(--text-sm); margin-top: var(--space-3); }
</style>
