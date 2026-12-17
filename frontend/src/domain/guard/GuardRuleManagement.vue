<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, Eye } from '@lucide/vue'
import { UButton, UCard, UIconButton, UNotice, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatNumber, t } from '@/i18n'
import { fmtRelative } from '@/utils/format'
import GuardCandidateDialog from './GuardCandidateDialog.vue'
import GuardLearning from './GuardLearning.vue'
import GuardRules from './GuardRules.vue'
import { getPendingDrafts, guardCategoryLabel, guardListKey, guardRuleLabel, useGuardState } from './state'

/**
 * 规则管理单页：待审核的候选规则以卡片置于规则目录上方。
 * 全部候选记录（含已忽略、已停用）是下钻页面：push 进入、返回或后退回到规则目录，不与候选详情弹窗叠加。
 */
const route = useRoute(), router = useRouter(), state = useGuardState()
const allCandidates = computed(() => route.query.view === 'candidates')
function openAll() { void router.push({ query: { tab: 'rules', view: 'candidates' } }) }
function backToCatalog() { if (window.history.state?.back) router.back(); else void router.replace({ query: { tab: 'rules' } }) }
// 只列已形成规则草稿的待审核候选；仅有证据的候选在“全部候选记录”中查看。
const { data: pending, pending: refreshing, error, refresh } = useRemoteData(signal => { void state.asOf.value; return getPendingDrafts(state.query.value.protocol, { signal, silent: true }) }, { cache: 'guard.pendingDrafts', key: () => state.query.value.protocol, enabled: () => !allCandidates.value })
const rows = computed(() => (pending.value ?? []).slice(0, 5).map(item => ({ ...item, id: String(item.id), candidateId: item.id })))
const columns = computed<TableColumn[]>(() => [
  { key: 'rule', label: t('console.guard.candidateColumns.rule'), minWidth: '240px' },
  { key: 'category', label: t('console.guard.ruleFields.category'), width: '120px', kind: 'tag' },
  { key: 'evidence', label: t('console.guard.candidateColumns.evidence'), width: '96px', kind: 'number' },
  { key: 'lastSeenAt', label: t('console.guard.candidateColumns.lastSeenAt'), width: '110px', kind: 'time' },
  { key: 'actions', label: '', width: '88px', kind: 'actions' },
])
const reviewing = ref<number | null>(null), position = ref(0), savedSelection = ref<number | null>(null)
function close() { reviewing.value = null; savedSelection.value = null }
// 新建草稿使用 id=0，不属于当前分页，保存后仍在原对话框内审核和发布。
function newDraft() { savedSelection.value = null; position.value = 0; reviewing.value = 0 }
// 刷新失败时保留保存后的恢复锚点，不能按旧快照翻条。
function review(index: number) { if (refreshing.value || error.value) return; savedSelection.value = null; position.value = index; reviewing.value = rows.value[index]?.candidateId ?? null }
function saved() { if (reviewing.value !== 0) savedSelection.value = reviewing.value; refresh(); state.refresh() }
watch([() => state.scope.value, allCandidates], close, { flush: 'sync' })
watch([pending, refreshing, error], ([value, busy, failed]) => {
  if (!value || busy || failed || reviewing.value === null || savedSelection.value !== reviewing.value) return
  // 发布或忽略后候选可能离开待办；保留仍存在的 ID，否则继续原位置，不能再加一跳过下一条。
  const existing = rows.value.findIndex(item => item.candidateId === reviewing.value)
  position.value = existing >= 0 ? existing : Math.min(position.value, rows.value.length - 1)
  reviewing.value = rows.value[position.value]?.candidateId ?? null
  savedSelection.value = null
})
</script>
<template>
  <div class="grm">
    <template v-if="allCandidates">
      <UButton class="grm__back" variant="ghost" @click="backToCatalog"><template #icon><ArrowLeft :size="14" /></template>{{ t('console.guard.backToRules') }}</UButton>
      <GuardLearning />
    </template>
    <template v-else>
      <UNotice v-if="error" tone="danger">{{ error }} <UButton :loading="refreshing" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
      <div class="grm__actions">
        <UButton size="sm" @click="openAll">{{ t('console.guard.allCandidates') }}</UButton>
        <UButton size="sm" @click="newDraft">{{ t('console.guard.manualDraft') }}</UButton>
      </div>
      <UCard v-if="pending?.length" :title="t('console.guard.pendingCandidates', { count: formatNumber(pending.length) })" :description="t('console.guard.pendingCandidatesHint')" flush>
        <UTable :columns="columns" :rows="rows" @row-click="row => review(rows.findIndex(item => item.id === row.id))">
          <template #cell-rule="{ row }"><div class="grm__rule"><b>{{ row.rule ? guardRuleLabel({ id: row.rule.id, name: row.rule.name, source: 'custom' }) : t('console.guard.evidenceOnly') }}</b><span v-if="row.rule" class="mono faint">{{ row.rule.id }}</span></div></template>
          <template #cell-category="{ row }">{{ row.rule ? guardCategoryLabel(row.rule.category) : '—' }}</template>
          <template #cell-evidence="{ row }"><span class="mono">{{ formatNumber(row.evidenceCount) }}</span></template>
          <template #cell-lastSeenAt="{ row }"><span class="faint">{{ fmtRelative(Date.parse(row.lastSeenAt)) }}</span></template>
          <template #cell-actions="{ row }"><div class="row-actions" @click.stop><UIconButton :label="t('console.guard.reviewCandidate')" size="sm" @click="review(rows.findIndex(item => item.id === row.id))"><Eye :size="15" /></UIconButton></div></template>
        </UTable>
      </UCard>
      <GuardRules :key="guardListKey(route.query)" />
    </template>
    <GuardCandidateDialog :id="reviewing" :index="position" :total="reviewing === 0 ? 1 : rows.length" :navigation-loading="reviewing !== 0 && (refreshing || savedSelection !== null)" :navigation-error="reviewing === 0 ? undefined : error" @retry-navigation="refresh" @close="close" @saved="saved" @prev="review(position - 1)" @next="review(position + 1)" />
  </div>
</template>
<style scoped>
.grm { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--space-4); }
.grm__back { align-self: flex-start; }
.grm__actions { display: flex; justify-content: flex-end; gap: var(--space-2); }
.grm__rule { display: grid; gap: 2px; min-width: 0; }
.grm__rule .faint { font-size: var(--text-xs); }
</style>
