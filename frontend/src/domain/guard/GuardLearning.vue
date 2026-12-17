<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { UButton, UEmpty, UNotice, UPagination, USelect, UTable, UTag } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardCandidates } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useGuardState } from './state'
import { t, formatDate, formatNumber } from '@/i18n'
import { fmtRelative } from '@/utils/format'
import StatusText from '@/domain/shared/StatusText.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import GuardCandidateDialog from './GuardCandidateDialog.vue'
const state = useGuardState(), status = usePageState('guard.learning.status', 'pending'), page = usePageState('guard.learning.page', 1), pageSize = usePageState('guard.learning.size', 20), selected = ref<number | null>(null), position = ref(0), pendingPosition = ref<number | null>(null)
const savedSelection = ref<number | null>(null)
const route = useRoute(), router = useRouter(), ruleId = computed(() => typeof route.query.ruleId === 'string' ? route.query.ruleId : undefined)
// 规则跨平台共享；从历史命中定位撤回候选时，不受证据来源协议或上次待审核筛选限制。
const protocol = computed(() => ruleId.value ? undefined : state.query.value.protocol)
watch(ruleId, value => { if (value) { status.value = ''; page.value = 1 } }, { immediate: true, flush: 'sync' })
usePageScope('guard.learning', () => JSON.stringify([protocol.value, ruleId.value]), page)
watch([status, pageSize, () => state.scope.value, ruleId], () => { page.value = 1; selected.value = null; pendingPosition.value = null; savedSelection.value = null })
const { data, loading, pending, error, refresh } = useRemoteData(signal => { void state.asOf.value; return getGuardCandidates({ page: page.value, pageSize: pageSize.value, protocol: protocol.value, ruleId: ruleId.value, status: status.value || undefined }, { signal, silent: true }) }, { cache: 'guard.learning', key: () => JSON.stringify([protocol.value, ruleId.value, status.value, page.value, pageSize.value]) })
function clearRule() { void router.replace({ query: { ...route.query, ruleId: undefined } }) }
const rows = computed(() => data.value?.items.map(item => ({ ...item, candidateId: item.id, id: String(item.id) })) ?? [])
// 跨页期间列表可能缩短，不能把不存在的目标替换成第一页或最后一条。
const missingTarget = computed(() => pendingPosition.value !== null && savedSelection.value === null && !pending.value && !error.value && !!data.value && !data.value.items[pendingPosition.value])
const navigationError = computed(() => error.value || (missingTarget.value ? t('console.recordUnavailable') : ''))
const columns = computed<TableColumn[]>(() => [
  { key: 'status', label: t('console.guard.candidateColumns.status'), width: '96px' },
  { key: 'rule', label: t('console.guard.candidateColumns.rule'), minWidth: '240px' },
  { key: 'source', label: t('console.guard.candidateColumns.source'), width: '130px', kind: 'tag' },
  { key: 'protocol', label: t('console.guard.candidateColumns.protocol'), width: '64px', kind: 'tag' },
  { key: 'evidence', label: t('console.guard.candidateColumns.evidence'), width: '130px' },
  { key: 'rationale', label: t('console.guard.rationale'), minWidth: '260px' },
  { key: 'lastSeenAt', label: t('console.guard.candidateColumns.lastSeenAt'), width: '100px', kind: 'time' },
  { key: 'actions', label: '', width: '90px', kind: 'actions' },
])
const qualityTint = (value: string) => value === 'complete' ? 'tint-green' : value === 'truncated' ? 'tint-orange' : 'is-neutral'
const sourceTint = (value: string) => value === 'upstream_policy' ? 'tint-orange' : value === 'upstream_refusal' ? 'tint-red' : 'is-neutral'
function open(id: number) { selected.value = id; position.value = rows.value.findIndex(row => row.candidateId === id) }
function close() {
  if (missingTarget.value) page.value = Math.max(1, Math.ceil(data.value!.total / pageSize.value))
  selected.value = null; pendingPosition.value = null; savedSelection.value = null
}
function updated() { savedSelection.value = selected.value; refresh(); state.refresh() }
function navigate(direction: number) {
  if (pending.value || error.value) return
  const target = position.value + direction
  if (target >= 0 && target < rows.value.length) { position.value = target; selected.value = rows.value[target]!.candidateId }
  else if (direction < 0 && page.value > 1) { pendingPosition.value = pageSize.value - 1; page.value-- }
  else if (direction > 0 && page.value * pageSize.value < (data.value?.total ?? 0)) { pendingPosition.value = 0; page.value++ }
}
// 跨页和保存后都要等本轮列表读取成功，缓存或失败时保留原候选及待定位的位置。
watch([data, pending, error], ([value, waiting, failed]) => {
  if (!value || waiting || failed || missingTarget.value) return
  const maxPage = Math.max(1, Math.ceil(value.total / pageSize.value))
  if (page.value > maxPage) { page.value = maxPage; pendingPosition.value = selected.value === null ? null : 0; return }
  if (pendingPosition.value !== null) {
    position.value = Math.min(pendingPosition.value, value.items.length - 1)
    selected.value = value.items[position.value]?.id ?? null; pendingPosition.value = null
  } else if (selected.value !== null && savedSelection.value === selected.value) {
    // 发布或忽略后当前候选可能离开筛选结果；从原位置继续，不能再加一跳过下一条。
    const existing = value.items.findIndex(item => item.id === selected.value)
    position.value = existing >= 0 ? existing : Math.min(position.value, value.items.length - 1)
    selected.value = value.items[position.value]?.id ?? null
  }
  savedSelection.value = null
}, { immediate: true })
</script>
<template>
  <UNotice tone="info">{{ t('console.guard.candidateEvidenceHint') }}</UNotice>
  <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
  <ListPanel>
    <template #toolbar><ListToolbar><template #filters><USelect v-model="status" :options="['', 'pending', 'published', 'dismissed', 'disabled'].map(value => ({ value, label: t(value ? 'console.guard.candidateState.' + value : 'console.guard.allStates') }))" :aria-label="t('console.guard.candidateColumns.status')" /></template><template v-if="ruleId" #actions><UTag :label="t('console.guard.candidateColumns.rule')" :value="ruleId" @remove="clearRule" /></template></ListToolbar></template>
    <UTable :columns="columns" :rows="rows" :loading="loading" row-tier="double" :interactive="false">
      <template #cell-status="{ row }"><StatusText :tone="row.status === 'published' ? 'ok' : row.status === 'pending' ? 'warn' : 'neutral'">{{ t('console.guard.candidateState.' + row.status) }}</StatusText></template>
      <template #cell-rule="{ row }"><div class="gl__rule"><b>{{ row.rule?.name || row.rule?.id || t('console.guard.evidenceOnly') }}</b><span class="faint">{{ row.rule?.category ?? '—' }} {{ t('console.guard.vabab465b2a') }} {{ row.rule?.weight ?? '—' }}</span></div></template>
      <template #cell-source="{ row }"><span class="gl__chip" :class="sourceTint(row.source)">{{ t('console.guard.candidateSource.' + row.source) }}</span></template>
      <template #cell-protocol="{ row }"><ProviderMark :provider="row.protocol || 'unknown'" :label="false" /></template>
      <template #cell-evidence="{ row }"><div class="gl__ev"><span class="num">{{ formatNumber(row.evidenceCount) }} {{ t('common.vf004f1d84c') }}</span><span class="gl__chip" :class="qualityTint(row.evidenceQuality)">{{ t('console.guard.quality.' + row.evidenceQuality) }}</span></div></template>
      <template #cell-rationale="{ row }"><span class="muted gl__why" :title="row.rationalePreview">{{ row.rationalePreview }}</span></template>
      <template #cell-lastSeenAt="{ row }"><span :title="formatDate(row.lastSeenAt)">{{ fmtRelative(Date.parse(row.lastSeenAt)) }}</span></template>
      <template #cell-actions="{ row }"><div class="row-actions" @click.stop><UButton size="sm" :disabled="pending || !!error" @click="open(row.candidateId)">{{ row.status === 'pending' ? t('console.guard.v948c5c16d8') : t('console.guard.vdb8db05304') }}</UButton></div></template>
      <template #empty><UEmpty :title="t('console.guard.v6312acc1a2')" :hint="t('console.guard.v7478b86a65')" /></template>
    </UTable>
    <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="loading" /></template>
  </ListPanel>
  <GuardCandidateDialog :id="selected" :index="(page - 1) * pageSize + position" :total="data?.total ?? 0" :navigation-loading="pending || pendingPosition !== null || savedSelection !== null" :navigation-error="navigationError" @retry-navigation="refresh" @close="close" @saved="updated" @prev="navigate(-1)" @next="navigate(1)" />
</template>
<style scoped>
.gl__rule { display: grid; line-height: 1.4; font-size: var(--text-sm); min-width: 0; }
.gl__chip { display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 600; white-space: nowrap; background: var(--tint-bg); color: var(--tint-fg); }
.gl__chip.is-neutral { background: var(--surface-2); color: var(--text-2); }
.gl__rule .faint { font-size: var(--text-xs); }
.gl__ev { display: flex; align-items: center; gap: 8px; }
.gl__why { display: block; overflow: hidden; text-overflow: ellipsis; cursor: pointer; }
.gl__text { font-size: var(--text-sm); line-height: 1.6; }
.gl__pre { margin: 0; padding: var(--space-3); white-space: pre-wrap; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.gl__hint { margin-top: var(--space-2); font-size: var(--text-xs); }
</style>
