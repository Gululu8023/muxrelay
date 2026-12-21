<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { useRoute } from 'vue-router'
import { keyAvailability } from '@/domain/key/keyAvailability'
import { copyKeyText } from '@/domain/key/copyKeyText'
import { ChartColumn, Copy, Ellipsis, KeyRound, Pencil, Plus, Power, RotateCcw, Search, Trash2, SquareTerminal } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { ACTION_TONE, UButton, UColumnSettings, UDialog, UEmpty, UField, UIconButton, UInput, UMenu, UNotice, UPagination, USegmented, USelect, UTable, UUnlimited } from '@/ui'
import type { MenuItem, TableColumn } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import EnumChip from '@/domain/shared/EnumChip.vue'
import GroupSwatches from '@/domain/shared/GroupSwatches.vue'
import { useToast } from '@/composables/useToast'
import { fmtCompact, fmtRelative } from '@/utils/format'
import KeyFormDialog from '@/domain/key/KeyFormDialog.vue'
import KeyUseDialog from '@/domain/key/KeyUseDialog.vue'
import KeyQuotaInline from '@/domain/key/KeyQuotaInline.vue'
import KeyBatchDialog from '@/domain/key/KeyBatchDialog.vue'
import KeyStatisticsDialog from '@/domain/key/KeyStatisticsDialog.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import BatchSummary from '@/patterns/BatchSummary.vue'
import BatchResults from '@/patterns/BatchResults.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import { useColumnVisibility } from '@/composables/useColumnVisibility'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { ApiError } from '@/api/request'
import { getApiKeys, mutateApiKey, revealApiKey } from '@/api/modules/keys'
import type { ApiKey, BudgetPeriod, KeyAction } from '@/api/modules/keys'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'

const route = useRoute()
const search = usePageState('keys.search', ''), status = usePageState('keys.status', 'all'), sort = usePageState('keys.sort', 'createdAt')
const page = usePageState('keys.page', 1), pageSize = usePageState('keys.size', 20)
usePageScope('keys', () => JSON.stringify([route.query.q, route.query.status]), page)
function applyRouteFilters(query: typeof route.query) {
  const requestedStatus = typeof query.status === 'string' && ['all', 'ok', 'limited', 'disabled', 'near'].includes(query.status) ? query.status : undefined
  if (typeof query.q !== 'string' && requestedStatus === undefined) return false
  // 明确下钻替换整组筛选；普通返回恢复缓存，不能把旧搜索或状态叠加到链接条件上。
  const nextSearch = typeof query.q === 'string' ? query.q : '', nextStatus = requestedStatus ?? 'all'
  if (search.value !== nextSearch || status.value !== nextStatus) page.value = 1
  search.value = nextSearch; status.value = nextStatus
  return true
}
applyRouteFilters(route.query)
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch(() => route.query, query => {
  if (route.name === 'keys' && applyRouteFilters(query)) submitSearch()
})
watch([searchQuery, status, sort, pageSize], () => { page.value = 1 }, { flush: 'sync' })
const { data, loading, error, refresh } = useRemoteData(signal => getApiKeys({
  page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined,
  availability: ['ok', 'limited', 'disabled'].includes(status.value) ? status.value as 'ok' | 'limited' | 'disabled' : undefined,
  nearLimit: status.value === 'near', sortBy: sort.value as 'createdAt' | 'lastUsedAt' | 'name',
  sortDirection: sort.value === 'name' ? 'asc' : 'desc',
}, { signal, silent: true }), { cache: 'keys', key: () => JSON.stringify([searchQuery.value, status.value, sort.value, page.value, pageSize.value]) })
watch(data, value => { if (value) page.value = Math.min(page.value, Math.max(1, Math.ceil(value.total / pageSize.value))) })
const rows = computed(() => data.value?.items ?? [])
const selection = ref(new Map<string, ApiKey>())
const selected = computed(() => new Set(selection.value.keys()))
const allSelected = computed(() => rows.value.length > 0 && rows.value.every(row => selection.value.has(row.id)))
const someSelected = computed(() => rows.value.some(row => selection.value.has(row.id)))
function toggle(id: string) { if (!selection.value.delete(id)) selection.value.set(id, rows.value.find(row => row.id === id)!) }
function toggleAll() { const remove = allSelected.value; for (const row of rows.value) { if (remove) selection.value.delete(row.id); else selection.value.set(row.id, row) } }
const statusOptions = computed(() => [
  { value: 'all', label: t('console.key.allStatus') }, { value: 'ok', label: t('console.key.availability.available') }, { value: 'limited', label: t('console.key.availability.limited') },
  { value: 'disabled', label: t('console.disabled') }, { value: 'near', label: t('console.key.near') },
])
const allColumns = computed<TableColumn[]>(() => [
  { key: 'name', label: t('console.key.name'), minWidth: '200px' },
  { key: 'prefix', label: t('console.key.prefix'), width: '210px' },
  // 限流时第二行显示「预计 <日期时间> 恢复」，需容下完整时间
  { key: 'status', label: t('console.key.status'), width: '220px' },
  { key: 'groups', label: t('console.key.scope'), width: '200px' },
  { key: 'quota', label: t('console.key.quota'), width: '280px' },
  { key: 'limits', label: t('console.key.liveConcurrency'), width: '110px', kind: 'number' },
  { key: 'today', label: t('console.key.today'), width: '120px', kind: 'number' },
  { key: 'lastUsedAt', label: t('console.key.lastUsedAt'), width: '100px', kind: 'time' },
  { key: 'createdAt', label: t('console.key.createdAt'), width: '190px', kind: 'time' },
  { key: 'actions', label: t('console.actions'), width: '150px', kind: 'actions' },
])
const { columns, options: columnOptions, toggle: toggleColumn, reset: resetColumns } = useColumnVisibility('keys', () => allColumns.value, ['name', 'prefix', 'status', 'groups', 'quota', 'limits', 'today', 'lastUsedAt', 'actions'], ['name'])
const form = ref<{ open: boolean, key: ApiKey | null }>({ open: false, key: null })
const using = ref<ApiKey | null>(null)
const statistics = ref<ApiKey | null>(null), batch = ref<ApiKey[] | null>(null)
const menu = (): MenuItem[] => [
  { key: 'statistics', label: t('console.key.statistics.open'), icon: ChartColumn },
  { key: 'reset-budget', label: t('console.key.reset'), icon: RotateCcw },
  { key: 'delete', label: t('console.delete'), icon: Trash2, danger: true, divider: true },
]
const pending = ref<{ action: KeyAction, items: ApiKey[] } | null>(null)
const resetPeriod = ref<BudgetPeriod>('weekly')
const resetOptions = computed(() => (['weekly', 'thirtyDay', 'lifetime', 'all'] as const)
  .map(value => ({ value, label: t(value === 'all' ? 'console.all' : 'console.key.' + value + 'Short') })))
const busy = ref(false), stopped = ref(false)
type Outcome = { id: string, label: string, state: 'pending' | 'success' | 'failed' | 'skipped' | 'unknown', message?: string, active?: boolean }
const outcomes = ref<Outcome[]>([])
const controller = new AbortController()
onScopeDispose(() => controller.abort())
function requestAction(action: KeyAction, items: ApiKey[]) { if (!busy.value) { pending.value = { action, items }; outcomes.value = []; resetPeriod.value = 'weekly' } }
function closeAction() { if (!busy.value) { pending.value = null; outcomes.value = [] } }
// 确认与结果在同一弹窗：删除与重置置顶警告（重置文案随范围变化），启用与停用的说明放描述；摘要按当前状态分布。
const actionWarning = computed(() => pending.value?.action === 'delete' ? t('console.key.actionHint.delete') : pending.value?.action === 'reset-budget' ? t('console.key.resetHints.' + resetPeriod.value) : '')
const actionDescription = computed(() => pending.value && (pending.value.action === 'enable' || pending.value.action === 'disable') && !outcomes.value.length ? t('console.key.actionHint.' + pending.value.action) : undefined)
const actionSummary = computed(() => {
  const items = pending.value?.items ?? []
  return (['enabled', 'disabled'] as const).map(key => ({ key, label: t('console.' + key), count: items.filter(item => item.enabled === (key === 'enabled')).length })).filter(group => group.count)
})
const actionItems = computed(() => (pending.value?.items ?? []).map(item => ({ id: item.id, label: item.name, key: item })))
function menuAction(action: string, item: ApiKey) { if (action === 'statistics') statistics.value = item; else requestAction(action as KeyAction, [item]) }
function batchSaved(ids: string[]) { for (const id of ids) selection.value.delete(id); refresh() }
async function confirm() {
  if (!pending.value || busy.value) return
  const { action, items } = pending.value
  const period = resetPeriod.value
  busy.value = true; stopped.value = false
  outcomes.value = items.map(item => ({ id: item.id, label: item.name, state: 'pending' }))
  for (const [index, item] of items.entries()) {
    const result = outcomes.value[index]!
    if (stopped.value || controller.signal.aborted) { result.state = 'skipped'; continue }
    // 正在提交的项在结果列表中显示为处理中，其余等待项显示为等待中。
    result.active = true
    try {
      await mutateApiKey(action, item.id, { signal: controller.signal, silent: true }, period)
      result.state = 'success'; selection.value.delete(item.id)
    } catch (cause) {
      const rejected = cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408
      result.state = rejected ? 'failed' : 'unknown'; result.message = operationError(cause)
      // 未确认提交结果时停止后续操作；保留未成功项，要求核对当前服务端状态后再发新命令。
      if (!rejected) stopped.value = true
    } finally { result.active = false }
  }
  busy.value = false
  if (!controller.signal.aborted) refresh()
}
const toast = useToast()
const copying = ref(new Set<string>())
async function copySecret(item: ApiKey) {
  if (copying.value.has(item.id)) return
  copying.value.add(item.id)
  try {
    // 完整密钥仅在复制意图中读取，不进入列表、预览或持久化状态。
    const result = await revealApiKey(item.id, { signal: controller.signal, silent: true })
    if (controller.signal.aborted) return
    const copied = await copyKeyText(result.plaintextKey)
    if (!controller.signal.aborted) toast.push(t(copied ? 'console.copied' : 'console.key.copyFailed'), copied ? 'success' : 'danger')
  } catch (cause) { if (!controller.signal.aborted) toast.push(operationError(cause), 'danger') }
  finally { copying.value.delete(item.id) }
}
function saved() { if (form.value.key) selection.value.delete(form.value.key.id); refresh() }
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.nav.keys')" :description="t('console.key.pageHint')" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar>
        <template #filters><UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.key.search')" :aria-label="t('console.key.search')" clearable><template #icon><Search :size="14" /></template></UInput><USelect v-model="status" :options="statusOptions" :aria-label="t('console.key.status')" /></template>
        <template #actions><UColumnSettings :options="columnOptions" @toggle="toggleColumn" @reset="resetColumns" /><UButton variant="primary" @click="form = { open: true, key: null }"><template #icon><Plus :size="15" /></template>{{ t('console.key.create') }}</UButton></template>
      </ListToolbar></template>
      <template v-if="selection.size" #bulk><BulkBar :count="selection.size" @clear="selection.clear()">
        <UButton size="sm" :disabled="busy" @click="batch = [...selection.values()]">{{ t('console.key.bulk.edit') }}</UButton>
        <UButton v-for="action in (['enable', 'disable', 'reset-budget', 'delete'] as const)" :key="action" size="sm" :disabled="busy" :variant="action === 'delete' ? 'danger' : 'secondary'" @click="requestAction(action, [...selection.values()])">{{ t('console.key.action.' + action) }}</UButton>
      </BulkBar></template>
      <UTable :columns="columns" :rows="rows" :loading="loading" selectable row-tier="double" :row-dim="row => !row.enabled" :selected="selected" :all-selected="allSelected" :some-selected="someSelected" @toggle="toggle" @toggle-all="toggleAll" :interactive="false">
        <template #cell-name="{ row }"><div class="keys__name"><b>{{ row.name }}</b><span class="faint">{{ row.label }}</span></div></template>
        <template #cell-prefix="{ row }"><span class="keys__secret" @click.stop><span class="mono">{{ row.prefix }}<span class="faint">••••••••</span></span><UIconButton :label="t('console.key.copySecret')" size="sm" :disabled="copying.has(row.id)" @click="copySecret(row)"><Copy :size="13" /></UIconButton></span></template>
        <template #cell-status="{ row }"><div class="keys__state" :title="keyAvailability(row).reason"><StatusText :tone="keyAvailability(row).tone">{{ keyAvailability(row).label }}</StatusText><span v-if="keyAvailability(row).recover" class="keys__recover" :title="keyAvailability(row).recover">{{ keyAvailability(row).recover }}</span></div></template>
        <template #cell-groups="{ row }"><GroupSwatches v-if="row.groups.length" :groups="row.groups" labeled /><EnumChip v-else :label="t('console.key.allAccounts')" :title="t('console.key.v5a4901b0a6')" /></template>
        <template #cell-quota="{ row }"><KeyQuotaInline :key-item="row" /></template>
        <template #cell-limits="{ row }"><div class="keys__stack mono"><span>{{ row.liveConcurrency === null ? t('console.unknown') : formatNumber(row.liveConcurrency) }} / <UUnlimited v-if="row.maxConcurrency === 0" /><template v-else>{{ formatNumber(row.maxConcurrency) }}</template></span><span class="faint">RPM {{ row.requestsPerMinute === 0 ? '∞' : formatNumber(row.requestsPerMinute) }}</span></div></template>
        <template #cell-today="{ row }"><div class="keys__stack" :title="t('console.key.todayHint')"><span>{{ row.today ? t('console.key.requestCount', { count: fmtCompact(row.today.requests) }) : t('console.unknown') }}</span><span class="faint" :title="formatUsd(row.today?.costUsd ?? null, 'exact')">{{ formatUsd(row.today?.costUsd ?? null) }}<small v-if="row.today?.unknownCostCount || row.today?.hasMissingContributionCost" class="is-warnc" :title="t('console.key.missingCost')"> †</small><small v-if="row.today?.pendingCount" :title="t('console.key.pendingCost')"> …</small><small v-if="row.today?.contributionCount" :title="t('console.key.contributedCost')"> ‡</small></span></div></template>
        <template #cell-lastUsedAt="{ row }"><span :title="row.lastUsedAt ? formatDate(row.lastUsedAt) : undefined">{{ row.lastUsedAt ? fmtRelative(Date.parse(row.lastUsedAt)) : t('console.key.never') }}</span></template>
        <template #cell-createdAt="{ row }"><span class="mono">{{ formatDate(row.createdAt) }}</span></template>
        <template #cell-actions="{ row }"><div class="row-actions" @click.stop>
          <UIconButton :label="t('console.key.use')" size="sm" :tone="ACTION_TONE.use" @click="using = row"><SquareTerminal :size="15" /></UIconButton>
          <UIconButton :label="t('console.edit')" size="sm" :tone="ACTION_TONE.edit" @click="form = { open: true, key: row }"><Pencil :size="15" /></UIconButton>
          <UIconButton :label="t(row.enabled ? 'console.disable' : 'console.enable')" size="sm" :disabled="busy" :tone="ACTION_TONE.toggle" @click="requestAction(row.enabled ? 'disable' : 'enable', [row])"><Power :size="15" /></UIconButton>
          <UMenu :items="menu()" @select="action => menuAction(action, row)"><template #trigger="{ toggle: toggleMenu, open }"><UIconButton :label="t('console.actions')" size="sm" :pressed="open" @click="toggleMenu"><Ellipsis :size="16" /></UIconButton></template></UMenu>
        </div></template>
        <template #empty><UEmpty v-if="search || status !== 'all'" :title="t('console.key.vc770b3f6e6')" :hint="t('common.v4c80675db4')" /><UEmpty v-else :title="t('console.key.v701dea2a58')" :hint="t('console.key.vf9fed62022')"><template #action><UButton variant="primary" size="sm" @click="form = { open: true, key: null }">{{ t('console.key.create') }}</UButton></template></UEmpty></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" /></template>
    </ListPanel>
    <KeyFormDialog :open="form.open" :key-item="form.key" @close="form.open = false" @saved="saved" />
    <KeyUseDialog :key-item="using" @close="using = null" />
    <KeyStatisticsDialog :key-item="statistics" @close="statistics = null" />
    <KeyBatchDialog :items="batch" @close="batch = null" @saved="batchSaved" />
    <UDialog :open="!!pending" :title="t('console.key.action.' + (pending?.action ?? 'delete'))" :description="actionDescription" size="sm" @close="closeAction">
      <div class="keys__batch">
        <template v-if="!outcomes.length">
          <UNotice v-if="actionWarning" tone="warn">{{ actionWarning }}</UNotice>
          <BatchSummary :title="t('console.key.selectedCount', { count: pending?.items.length ?? 0 })" :groups="actionSummary" :items="actionItems">
            <template #item="{ item }"><KeyRound :size="15" class="key-icon" /><span class="key-name">{{ item.label }}</span></template>
            <template #meta="{ item }"><span v-if="!item.key.enabled" class="faint">{{ t('console.disabled') }}</span><GroupSwatches v-if="item.key.groups.length" :groups="item.key.groups" labeled /><span v-else>{{ t('console.key.allAccounts') }}</span></template>
          </BatchSummary>
          <UField v-if="pending?.action === 'reset-budget'" :label="t('console.key.resetScope')">
            <USegmented v-model="resetPeriod" :options="resetOptions" :aria-label="t('console.key.resetScope')" />
          </UField>
        </template>
        <BatchResults v-else :items="outcomes" />
      </div>
      <template #footer>
        <UButton v-if="busy" :disabled="stopped" @click="stopped = true">{{ t('console.key.stop') }}</UButton>
        <UButton v-else @click="closeAction">{{ t(outcomes.length ? 'console.close' : 'console.cancel') }}</UButton>
        <UButton v-if="!outcomes.length" :variant="pending?.action === 'delete' || pending?.action === 'reset-budget' ? 'danger' : 'primary'" @click="confirm">{{ t('console.key.action.' + (pending?.action ?? 'delete')) }}</UButton>
      </template>
    </UDialog>
  </div>
</template>
<style scoped>
.keys__name { display: grid; line-height: 1.35; min-width: 0; }
.keys__name span { font-size: var(--text-xs); overflow: hidden; text-overflow: ellipsis; }
.keys__secret { display: inline-flex; align-items: center; gap: 4px; font-size: var(--text-sm); }
.keys__stack { display: inline-grid; justify-items: end; gap: 2px; line-height: 1.35; font-variant-numeric: tabular-nums; }
.keys__stack > span:last-child { font-size: var(--text-xs); }
.kl { display: inline-flex; align-items: center; gap: 4px; }
.kl b { font-weight: 600; }

.key-icon { flex: none; color: var(--text-3); }
.key-name { overflow: hidden; text-overflow: ellipsis; }
.keys__batch { display: grid; gap: var(--space-4); }
.keys__state { display: grid; gap: 2px; min-width: 0; }
.keys__recover { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); color: var(--text-2); }
</style>
