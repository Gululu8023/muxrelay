<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { FlaskConical, Pencil, ScrollText, Search } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ACTION_TONE, UButton, UDialog, UEmpty, UIconButton, UInput, UNotice, UPagination, USelect, USwitch, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardCandidates, getGuardRules, getGuardRuleStats } from '@/api/modules/guard'
import type { GuardPolicy } from '@/api/modules/guard'
import { operationError } from '@/utils/errors'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageState } from '@/composables/usePageCache'
import { useGuardState, guardCategoryLabel, guardRuleLabel } from './state'
import { useGuardRuleToggle } from './useGuardRuleToggle'
import { t, formatNumber } from '@/i18n'
import CopyText from '@/domain/shared/CopyText.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import GuardCandidateDialog from './GuardCandidateDialog.vue'
import GuardSimulator from './GuardSimulator.vue'
const state = useGuardState(), search = usePageState('guard.rules.search', ''), category = usePageState('guard.rules.category', ''), source = usePageState('guard.rules.source', ''), page = usePageState('guard.rules.page', 1), pageSize = usePageState('guard.rules.size', 20)
const route = useRoute(), router = useRouter()
// 规则日志是下钻：push 进入审查日志，后退回到规则目录。
function showLogs(ruleId: string) { void router.push({ path: '/guard', query: { tab: 'records', ruleId } }) }
watch(() => route.query.ruleId, value => { if (typeof value === 'string') { search.value = value; category.value = ''; source.value = ''; page.value = 1 } }, { immediate: true })
const candidate = ref<number | null>(null), busy = ref(false), actionError = ref(''), simulating = ref(false), controller = new AbortController()
onScopeDispose(() => controller.abort())
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, category, source, pageSize], () => { page.value = 1 })
const { busy: toggling, error: toggleError, needsCheck, toggle: toggleRule } = useGuardRuleToggle(() => refresh())
const { data, loading, error, refresh } = useRemoteData(async signal => {
  void state.asOf.value
  const value = await getGuardRules({ page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined, category: category.value || undefined, source: source.value || undefined }, { signal, silent: true })
  if (!signal.aborted) needsCheck.value = false
  return value
}, { cache: 'guard.rules', key: () => JSON.stringify([searchQuery.value, category.value, source.value, page.value, pageSize.value]) })
// 版本已变或结果未知时自动读取最新规则状态；读取成功即解除锁定，开关显示最新状态，由操作者核对后决定是否重新操作，不自动重发
watch(needsCheck, value => { if (value) refresh() })
// 命中统计与概览同为近 24 小时；统计失败不影响规则目录本身。
const { data: stats } = useRemoteData(signal => { void state.asOf.value; return getGuardRuleStats({ protocol: state.query.value.protocol }, { signal, silent: true }) }, { cache: 'guard.ruleStats', key: () => state.query.value.protocol })
const statsById = computed(() => new Map((stats.value?.items ?? []).map(item => [item.ruleId, item])))
// 顺序：稳定标识 → 显示名称 → 类别 → 作用（决定权重如何生效）→ 权重 → 实际命中 → 来源 → 启用。
// 列宽为基准宽度，合计约 1000px，1280px 视口下不出现横向滚动。
const columns = computed<TableColumn[]>(() => [
  { key: 'id', label: t('console.guard.ruleFields.id'), width: '22%' },
  { key: 'name', label: t('console.guard.ruleFields.name'), minWidth: '180px' },
  { key: 'category', label: t('console.guard.ruleFields.category'), width: '110px', kind: 'tag' },
  { key: 'traits', label: t('console.guard.ruleFields.effect'), width: '100px', kind: 'tag' },
  { key: 'weight', label: t('console.guard.ruleFields.weight'), width: '100px', kind: 'number' },
  { key: 'hits', label: t('console.guard.ruleHits'), width: '100px', kind: 'number' },
  { key: 'source', label: t('console.guard.ruleFields.source'), width: '72px', kind: 'tag' },
  { key: 'enabled', label: t('console.guard.ruleFields.enabled'), width: '64px', kind: 'tag' },
  { key: 'actions', label: '', width: '80px', kind: 'actions' },
])
function toggle(row: GuardPolicy['rules'][number], value: boolean) {
  if (loading.value || !data.value) return
  void toggleRule(row.id, value, data.value.configRevision, data.value.rulesRevision)
}
async function editMetadata(row: GuardPolicy['rules'][number]) {
  if (busy.value) return
  const signal = controller.signal; busy.value = true; actionError.value = ''
  try {
    const value = await getGuardCandidates({ page: 1, pageSize: 1, status: 'published', ruleId: row.id }, { signal, silent: true })
    if (signal.aborted) return
    if (value.total !== 1) { actionError.value = t('console.guard.ruleChanged'); return }
    candidate.value = value.items[0]!.id
  } catch (cause) { if (!signal.aborted) actionError.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template><div class="rules">
  <UNotice v-if="error || actionError || toggleError" tone="danger">{{ error || actionError || toggleError }}</UNotice>
  <UNotice v-if="needsCheck || toggleError" tone="warn">{{ t(needsCheck ? (loading ? 'console.reconcile.reading' : 'console.guard.recheckOperation') : 'console.guard.recheckDone') }}<template v-if="needsCheck && !loading" #actions><UButton size="sm" @click="refresh">{{ t('console.reconcile.retry') }}</UButton></template></UNotice>
  <ListPanel><template #toolbar><ListToolbar><template #filters>
    <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.guard.ruleSearch')" :aria-label="t('console.guard.ruleSearch')" clearable><template #icon><Search :size="14" /></template></UInput>
    <USelect v-model="source" :options="['', 'builtin', 'custom'].map(value => ({ value, label: t('console.guard.ruleSource.' + (value || 'all')) }))" :aria-label="t('console.guard.ruleFields.source')" />
    <USelect v-model="category" :options="[{ value: '', label: t('console.guard.allCategories') }, ...(data?.categories ?? []).map(value => ({ value, label: guardCategoryLabel(value) }))]" :aria-label="t('console.guard.ruleFields.category')" />
  </template><template #actions><UButton @click="simulating = true"><template #icon><FlaskConical :size="14" /></template>{{ t('console.guard.v10a2795012') }}</UButton></template></ListToolbar></template>
  <UNotice v-if="data && !data.localTerminationEnabled" tone="info" class="gr__notice">{{ t('console.guard.v478252ed16') }}</UNotice>
  <UTable :columns="columns" :rows="data?.items ?? []" :loading="loading" :interactive="false">
    <template #cell-name="{ row }"><div class="gr__name"><b>{{ guardRuleLabel(row) }}</b><span v-if="row.summary" class="faint">{{ row.summary }}</span></div></template>
    <template #cell-id="{ row }"><span class="mono gr__id"><CopyText :text="row.id" /></span></template>
    <template #cell-hits="{ row }"><UButton v-if="statsById.get(row.id)" size="sm" variant="ghost" class="mono" :title="t('console.guard.ruleHitsHint')" @click="showLogs(row.id)">{{ formatNumber(statsById.get(row.id)!.hits) }} / {{ formatNumber(statsById.get(row.id)!.blocked) }}</UButton><span v-else class="faint mono">0</span></template>
    <template #cell-category="{ row }"><span class="gr__chip is-neutral" :title="row.category">{{ guardCategoryLabel(row.category) }}</span></template>
    <template #cell-weight="{ row }"><span class="gr__weight"><span class="mono">{{ formatNumber(row.weight) }}</span><i class="gr__bar"><i :style="{ width: Math.min(100, row.weight) + '%' }" /></i></span></template>
    <template #cell-traits="{ row }"><div class="gr__traits"><span v-if="row.localTermination" class="gr__chip is-neutral is-strict" :title="t('console.guard.v5d856c0606')"><i class="gr__dot" />{{ t('console.settings.affinity.strict') }}</span><span v-if="row.signalOnly" class="gr__chip is-neutral" :title="t('console.guard.signalOnly')">{{ t('console.guard.vf9ef695d77') }}</span><span v-if="row.observationOnly" class="gr__chip is-neutral" :title="t('console.guard.observationOnly')">{{ t('console.guard.vf262badacb') }}</span><span v-if="!row.localTermination && !row.signalOnly && !row.observationOnly" class="gr__chip is-neutral">{{ t('console.guard.vde907d10df') }}</span></div></template>
    <template #cell-source="{ row }"><span class="gr__chip is-neutral">{{ t('console.guard.ruleSource.' + row.source) }}</span></template>
    <template #cell-enabled="{ row }"><USwitch :model-value="row.enabled" :disabled="toggling || loading || needsCheck" :label="guardRuleLabel(row)" :title="t(row.enabled ? 'guardWorkflow.ruleSwitchOn' : 'guardWorkflow.ruleSwitchOff')" @update:model-value="value => toggle(row, value)" /></template>
    <template #cell-actions="{ row }"><div class="row-actions"><UIconButton :label="t('console.guard.ruleLogs')" size="sm" :tone="ACTION_TONE.use" @click="showLogs(row.id)"><ScrollText :size="15" /></UIconButton><UIconButton v-if="row.source === 'custom'" :label="t('console.guard.editMetadata')" size="sm" :tone="ACTION_TONE.edit" :disabled="busy" @click="editMetadata(row)"><Pencil :size="15" /></UIconButton></div></template>
    <template #empty><UEmpty :title="t('console.guard.noRules')" :hint="t('console.guard.v5b106073e5')" /></template>
  </UTable><template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="loading" /></template></ListPanel>
  <GuardCandidateDialog :id="candidate" metadata-only @close="candidate = null" @saved="refresh(); state.refresh()" />
  <UDialog :open="simulating" :title="t('console.guard.v10a2795012')" :description="t('console.guard.v1ce7d54572')" size="md" @close="simulating = false"><GuardSimulator /></UDialog>
</div></template>
<style scoped>
.gr__notice { margin: var(--space-3); }
.gr__name { display: grid; line-height: 1.4; min-width: 0; }
.gr__name .faint { font-size: var(--text-xs); overflow: hidden; text-overflow: ellipsis; }
.gr__traits { display: inline-flex; gap: 4px; }
.gr__dot { width: 6px; height: 6px; margin-right: 5px; border-radius: 50%; background: var(--danger-solid); }
.gr__chip.is-neutral.is-strict { color: var(--text); }
.gr__chip { display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 600; white-space: nowrap; background: var(--tint-bg); color: var(--tint-fg); }
.gr__chip.is-neutral { background: var(--surface-2); color: var(--text-2); }
.gr__weight { display: inline-flex; align-items: center; justify-content: flex-end; gap: 8px; }
.gr__bar { display: block; width: 56px; height: 4px; border-radius: 2px; background: var(--progress-track); overflow: hidden; }
.gr__bar > i { display: block; height: 100%; background: var(--accent); }
.rules { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--space-4); }
.gr__id { font-size: var(--text-xs); min-width: 0; overflow-wrap: anywhere; }
</style>