<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Ellipsis, Pencil, Plus, Power, Search, Users, Gauge, CircleAlert, Clock, Wifi, ListChecks, List, KeyRound, SlidersHorizontal, RefreshCw, RotateCcw, Download, Trash2 } from '@lucide/vue'
import { ACTION_TONE, UButton, UColumnSettings, UEmpty, UIconButton, UInput, UMenu, UNotice, UOverview, UPagination, USelect, UTable, UValue } from '@/ui'
import type { TableColumn, MenuItem } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import AccountAvatar from '@/domain/shared/AccountAvatar.vue'
import GroupSwatches from '@/domain/shared/GroupSwatches.vue'
import PlanTag from '@/domain/shared/PlanTag.vue'
import QuotaUsageCell from '@/domain/shared/QuotaUsageCell.vue'
import { quotaWindowLabel } from '@/domain/account/quotaWindowLabel'
import DirectorySelect from '@/domain/shared/DirectorySelect.vue'
import { fmtRelative } from '@/utils/format'
import AccountStatusBadge from '@/domain/account/AccountStatusBadge.vue'
import AccountDetails from '@/domain/account/AccountDetails.vue'
import AccountEditDialog from '@/domain/account/AccountEditDialog.vue'
import AccountCreateDialog from '@/domain/account/AccountCreateDialog.vue'
import AccountBatchGroupsDialog from '@/domain/account/AccountBatchGroupsDialog.vue'
import AccountInspectDialog from '@/domain/account/AccountInspectDialog.vue'
import AccountQuotaPolicyDialog from '@/domain/account/AccountQuotaPolicyDialog.vue'
import AccountProbeDialog from '@/domain/account/AccountProbeDialog.vue'
import ImportTasksDialog from '@/domain/account/ImportTasksDialog.vue'
import { useTaskState } from '@/composables/useTaskState'
import { getAccounts, getAccountDetail } from '@/api/modules/accounts'
import type { Account, AccountStatus } from '@/api/modules/accounts'
import { useScope } from '@/composables/useScope'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useColumnVisibility } from '@/composables/useColumnVisibility'
import { t, formatDate, formatNumber } from '@/i18n'
const route = useRoute(), router = useRouter(), { scope } = useScope()
const search = usePageState('accounts.search', ''), status = usePageState('accounts.status', 'all'), group = usePageState('accounts.group', 'all')
const page = usePageState('accounts.page', 1), pageSize = usePageState('accounts.size', 20), sortKey = usePageState('accounts.sort', 'createdAt'), sortDir = usePageState<'asc' | 'desc'>('accounts.direction', 'desc')
usePageScope('accounts', () => JSON.stringify([scope.value, route.query.q, route.query.status, route.query.group]), page)
const expanded = ref(new Set<string>()), editing = ref<Account | null>(null), creating = ref(false), reauth = ref<Account | null>(null)
const policy = ref<Account | null>(null)
// 测试连接在独立弹窗中进行，不占用展开区
const probing = ref<Account | null>(null)
function probe(account: Account) { probing.value = account }
const importOpen = ref(false), focusTask = ref<string | null>(null)
type Action = 'enable' | 'disable' | 'groups' | 'proxy' | 'recover' | 'refresh' | 'delete' | 'export'
const action = ref<Action>('enable'), actionItems = ref<Account[] | null>(null)
const inspecting = ref<Account | null>(null), inspectKind = ref<'models' | 'profile' | 'forecast' | 'credits' | 'concurrency'>('models')
const statuses: (AccountStatus | 'limited' | 'exhausting')[] = ['normal', 'limited', 'exhausting', 'quota_paused', 'quota_exhausted', 'rate_limited', 'disabled', 'error']
function applyRouteFilters(query: typeof route.query) {
  const requestedStatus = typeof query.status === 'string' && (query.status === 'all' || statuses.includes(query.status as AccountStatus)) ? query.status : undefined
  if (typeof query.q !== 'string' && typeof query.group !== 'string' && requestedStatus === undefined) return false
  // 明确下钻使用链接的完整筛选，不叠加缓存条件；未携带筛选的普通返回继续恢复浏览状态。
  const nextSearch = typeof query.q === 'string' ? query.q : '', nextGroup = typeof query.group === 'string' ? query.group : 'all', nextStatus = requestedStatus ?? 'all'
  if (search.value !== nextSearch || group.value !== nextGroup || status.value !== nextStatus) page.value = 1
  search.value = nextSearch; group.value = nextGroup; status.value = nextStatus
  return true
}
applyRouteFilters(route.query)
// 名称可以为空（如迁移来的账号）；只在显示层用邮箱前缀兜底，不回写名称，保留「用户是否设置过名称」的区别。
const displayName = (account: Account) => account.name.trim() || account.email?.split('@')[0] || ''
const statusLabel = (value: string) => t('console.account.' + (value === 'limited' || value === 'exhausting' ? 'filters.' : 'status.') + value)
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, status, group, scope, sortKey, sortDir, pageSize], () => { page.value = 1 }, { flush: 'sync' })
const { data, error, loading, refresh } = useRemoteData(signal => getAccounts({
  page: page.value, pageSize: pageSize.value, provider: scope.value === 'all' ? undefined : scope.value,
  search: searchQuery.value.trim() || undefined, status: status.value === 'all' ? undefined : status.value,
  groupId: group.value === 'all' ? undefined : group.value, sortBy: sortKey.value, sortDirection: sortDir.value,
}, { signal, silent: true }), { cache: 'accounts', key: () => JSON.stringify([scope.value, searchQuery.value, status.value, group.value, sortKey.value, sortDir.value, page.value, pageSize.value]) })
watch(data, value => { if (value) page.value = Math.min(page.value, Math.max(1, value.page.totalPages)) })
const { imports: importTasks, importRevision, refresh: refreshTasks } = useTaskState()
const runningImports = computed(() => importTasks.value.filter(item => !item.finishedAt).length)
watch(importRevision, () => refresh())
const filtered = computed(() => !!search.value || status.value !== 'all' || group.value !== 'all')
function clearFilters() { search.value = ''; status.value = 'all'; group.value = 'all' }
const rows = computed(() => data.value?.items ?? [])
const selection = ref(new Map<string, Account>())
const selected = computed(() => new Set(selection.value.keys()))
const allSelected = computed(() => rows.value.length > 0 && rows.value.every(row => selection.value.has(row.id)))
const someSelected = computed(() => rows.value.some(row => selection.value.has(row.id)))
function toggle(id: string) { if (!selection.value.delete(id)) selection.value.set(id, rows.value.find(row => row.id === id)!) }
function toggleAll() { const remove = allSelected.value; for (const row of rows.value) { if (remove) selection.value.delete(row.id); else selection.value.set(row.id, row) } }
function expand(id: string) { if (!expanded.value.delete(id)) expanded.value.add(id) }
function bulk(kind: Action, items = [...selection.value.values()]) { action.value = kind; actionItems.value = items }
function saved(ids: string[]) { for (const id of ids) selection.value.delete(id); refresh() }
function inspect(account: Account, kind: typeof inspectKind.value) { inspecting.value = account; inspectKind.value = kind }
function sort(key: string) { if (sortKey.value === key) sortDir.value = sortDir.value === 'asc' ? 'desc' : 'asc'; else { sortKey.value = key; sortDir.value = 'desc' } }
const allColumns = computed<TableColumn[]>(() => [
  { key: 'name', label: t('console.account.name'), minWidth: '240px', sortable: true },
  { key: 'status', label: t('console.account.state'), width: '150px' },
  { key: 'planType', label: t('console.account.subscription'), width: '96px', kind: 'tag' },
  { key: 'subscriptionExpiresAt', label: t('console.account.subscriptionExpiresAt'), width: '176px', nowrap: true, kind: 'time' },
  { key: 'quota', label: t('console.account.quota'), width: '300px', sortable: true },
  { key: 'recentSuccessRate', label: t('console.account.recent'), width: '128px', kind: 'number', sortable: true },
  { key: 'groups', label: t('console.account.groups'), width: '120px', kind: 'tag' },
  { key: 'lastUsedAt', label: t('console.account.lastUsedAt'), width: '104px', kind: 'time', sortable: true },
  { key: 'expiresAt', label: t('console.account.tokenExpires'), width: '176px', nowrap: true, kind: 'time', sortable: true },
  { key: 'createdAt', label: t('console.account.addedAt'), width: '176px', nowrap: true, kind: 'time', sortable: true },
  { key: 'actions', label: '', width: '150px', kind: 'actions' },
])
const { columns, options: columnOptions, toggle: toggleColumn, reset: resetColumns } = useColumnVisibility('accounts', () => allColumns.value, ['name', 'status', 'planType', 'subscriptionExpiresAt', 'quota', 'recentSuccessRate', 'groups', 'lastUsedAt', 'actions'], ['name'])
const exhausting = computed(() => {
  const summary = data.value?.summary
  if (!summary) return '—'
  return summary.exhaustingUnknown ? summary.exhausting ? '≥ ' + formatNumber(summary.exhausting) : '—' : summary.exhausting
})
const overview = computed(() => [
  { key: 'all', label: t('console.account.allAccounts'), value: data.value?.summary.total ?? '—', icon: Users, tone: 'accent' as const, hint: data.value ? t('console.account.overview.allHint', { normal: data.value.summary.normal, disabled: data.value.summary.disabled }) : '—' },
  { key: 'limited', label: statusLabel('limited'), value: data.value ? data.value.summary.quotaPaused + data.value.summary.quotaExhausted + data.value.summary.rateLimited : '—', icon: Clock, tone: 'warn' as const, hint: data.value ? t('console.account.overview.limitedHint', { rate: data.value.summary.rateLimited, quota: data.value.summary.quotaPaused + data.value.summary.quotaExhausted }) : '—' },
  { key: 'exhausting', label: statusLabel('exhausting'), value: exhausting.value, icon: Gauge, tone: 'warn' as const, hint: data.value?.summary.exhaustingUnknown ? t('console.account.overview.quotaUnknown', { count: data.value.summary.exhaustingUnknown }) : t('console.account.overview.exhaustingHint') },
  { key: 'error', label: t('console.account.status.error'), value: data.value?.summary.error ?? '—', icon: CircleAlert, tone: 'danger' as const, hint: t('console.account.overview.errorHint') },
])
function checkQuality(rows: Account[]) {
  void router.push({ name: 'quality', query: { provider: rows[0]?.provider, account: rows.map(row => row.id) } })
}
const canCheck = computed(() => selection.value.size <= 100 && new Set([...selection.value.values()].map(row => row.provider)).size === 1 && [...selection.value.values()].every(row => row.capabilities.qualityCheck && row.status === 'normal'))
function menu(account: Account): MenuItem[] {
  // 测试连接已是行内按钮，不在「更多」里重复
  return [{ key: 'models', label: t('console.account.models'), icon: List },
    ...(account.capabilities.qualityCheck && account.status === 'normal' ? [{ key: 'quality', label: t('quality.title'), icon: List }] : []),
    ...(account.authenticationKind === 'oauth' ? [{ key: 'reauth', label: t('console.account.reauth'), icon: KeyRound }] : []),
    ...(account.capabilities.quotaLimitsSupported || account.capabilities.quotaCredits ? [{ key: 'policy', label: t('console.account.policy'), icon: SlidersHorizontal }] : []),
    ...(account.hasRefreshToken ? [{ key: 'refresh', label: t('console.account.action.refresh'), icon: RefreshCw }] : []),
    { key: 'recover', label: t('console.account.action.recover'), icon: RotateCcw },
    { key: 'export', label: t('console.account.action.export'), icon: Download },
    { key: 'delete', label: t('console.account.action.delete'), icon: Trash2, danger: true, divider: true }]
}
function onMenu(account: Account, key: string) {
  if (key === 'quality') return checkQuality([account])
  if (key === 'policy') policy.value = account
  else if (key === 'models') inspect(account, 'models')
  else if (key === 'reauth') { focusTask.value = null; reauth.value = account; creating.value = true }
  else bulk(key as Action, [account])
}
watch(() => route.query, query => {
  // 同步监听会先于离页卸载触发，不能把其他页面的同名参数写入账号缓存。
  if (route.name !== 'accounts') return
  if (applyRouteFilters(query)) submitSearch()
  if (query.new === '1') { creating.value = true; const { new: _n, ...rest } = query; void router.replace({ query: rest }) }
}, { immediate: true, flush: 'sync' })
const { data: linked, error: linkedError } = useRemoteData(signal => typeof route.query.account === 'string' ? getAccountDetail({ accountId: route.query.account }, { signal, silent: true }) : Promise.resolve(null))
watch(linked, value => { if (value) editing.value = { ...value.account, credentialConfiguration: value.credentialConfiguration } })
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.account.title')" :description="t('console.account.description')" />
    <UOverview :items="overview" :selected="status === 'all' ? null : status" @select="key => status = key ?? 'all'" />
    <UNotice v-if="error || linkedError" tone="danger">{{ error || linkedError }}<UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar><template #filters>
        <UInput v-model="search" name="account-list-search" type="search" @keydown.enter="submitSearch" :placeholder="t('console.account.search')" :aria-label="t('console.account.search')" clearable><template #icon><Search :size="14" /></template></UInput>
        <USelect v-model="status" :options="[{ value: 'all', label: t('console.account.allStates') }, ...statuses.map(value => ({ value, label: statusLabel(value) }))]" :aria-label="t('console.account.state')" />
        <DirectorySelect v-model="group" kind="groups" empty-value="all" :empty-label="t('console.account.allGroups')" :label="t('console.account.groups')" />
      </template><template #actions><UColumnSettings :options="columnOptions" @toggle="toggleColumn" @reset="resetColumns" /><UButton @click="focusTask = null; importOpen = true"><template #icon><ListChecks :size="15" /></template>{{ t('console.account.tasks') }}<span v-if="runningImports" class="acc__run">{{ runningImports }}</span></UButton><UButton variant="primary" @click="focusTask = null; reauth = null; creating = true"><template #icon><Plus :size="15" /></template>{{ t('console.account.create') }}</UButton></template></ListToolbar></template>
      <template v-if="selection.size" #bulk><BulkBar :count="selection.size" @clear="selection.clear()"><UButton size="sm" :disabled="!canCheck" :title="t('quality.accept')" @click="checkQuality([...selection.values()])">{{ t('quality.title') }}</UButton><UButton v-for="kind in (['enable', 'disable', 'groups', 'proxy', 'export', 'delete'] as const)" :key="kind" size="sm" :variant="kind === 'delete' ? 'danger' : undefined" @click="bulk(kind)">{{ t('console.account.action.' + kind) }}</UButton></BulkBar></template>
      <UTable :columns="columns" :rows="rows" :loading="loading" selectable expandable row-tier="double" :selected="selected" :all-selected="allSelected" :some-selected="someSelected" :expanded="expanded" :sort-key="sortKey" :sort-dir="sortDir" :row-dim="row => !row.enabled" @toggle="toggle" @toggle-all="toggleAll" @toggle-expand="expand" @row-click="row => expand(row.id)" @sort="sort">
        <template #cell-name="{ row }"><div class="acc__row"><AccountAvatar :provider="row.provider" :auth="row.authenticationKind" /><div class="acc__id"><b v-if="displayName(row)">{{ displayName(row) }}</b><span class="mono faint">{{ row.email || row.accountId || row.id }}</span></div></div></template>
        <template #cell-status="{ row }"><AccountStatusBadge :status="row.status" :reason="row.errorMessage" :error-code="row.errorReason" :recover-at="row.quota.rateLimitedUntil" /></template>
        <template #cell-planType="{ row }"><PlanTag v-if="row.planType" :plan="row.planTypeDisplay" /><PlanTag v-else-if="row.authenticationKind === 'api_key'" plan="API" tint="info" strong /><UValue v-else :value="null" :unknown-hint="t('console.account.prototype.noSubscription')" /></template>
        <template #cell-subscriptionExpiresAt="{ row }"><span class="mono" :title="row.subscription ? t('console.account.subscriptionObservedAt', { time: formatDate(row.subscription.observedAt) }) : undefined"><UValue :value="row.subscription?.expiresAt ? formatDate(row.subscription.expiresAt) : null" /></span></template>
        <template #cell-quota="{ row }"><QuotaUsageCell :tokens="row.usage.totalTokens" :billing="row.authenticationKind === 'api_key' && !row.quota.windows.length ? 'metered' : 'quota'" :token-label="t('console.account.usageWindows.' + row.usage.windowKind)" :windows="row.quota.windows.slice(0, 2).map(window => ({ label: quotaWindowLabel(window), usedPercent: window.usedPercent, resetText: formatDate(window.resetAt) }))" :concurrency="{ used: row.capacity.usedSlots, max: row.capacity.totalSlots }" /></template>
        <template #cell-recentSuccessRate="{ row }"><span v-if="row.recent?.successRate == null" class="u-unknown" :title="t(row.status === 'disabled' ? 'console.account.prototype.disabledHint' : 'console.account.prototype.noRecent')">—</span><span v-else class="acc__recent" :title="formatDate(row.recent.asOf)"><b :class="row.recent.successRate < 90 ? 'is-danger' : row.recent.successRate < 98 ? 'is-warn' : 'is-ok'">{{ formatNumber(row.recent.successRate) }}%</b><span class="faint">{{ t('console.account.requestCount', { count: formatNumber(row.recent.requests) }) }}</span></span></template>
        <template #cell-groups="{ row }"><GroupSwatches :groups="row.groups" /></template>
        <template #cell-lastUsedAt="{ row }"><span :title="formatDate(row.usage.lastUsedAt)"><UValue :value="row.usage.lastUsedAt ? fmtRelative(Date.parse(row.usage.lastUsedAt)) : null" :unknown-hint="t('console.account.prototype.neverUsed')" /></span></template>
        <template #cell-expiresAt="{ row }"><span class="mono">{{ formatDate(row.accessTokenExpiresAt) }}</span></template>
        <template #cell-createdAt="{ row }"><span class="mono">{{ formatDate(row.addedAt) }}</span></template>
        <template #cell-actions="{ row }"><div class="row-actions" @click.stop><UIconButton :label="t('console.backup.probe')" size="sm" :tone="ACTION_TONE.test" @click="probe(row)"><Wifi :size="15" /></UIconButton><UIconButton :label="t('console.account.edit')" size="sm" :tone="ACTION_TONE.edit" @click="editing = row"><Pencil :size="15" /></UIconButton><UIconButton :label="t('console.account.action.' + (row.enabled ? 'disable' : 'enable'))" size="sm" :tone="ACTION_TONE.toggle" @click="bulk(row.enabled ? 'disable' : 'enable', [row])"><Power :size="15" /></UIconButton><UMenu :items="menu(row)" @select="key => onMenu(row, key)"><template #trigger="{ toggle: openMenu, open }"><UIconButton :label="t('console.account.more')" size="sm" :pressed="open" @click="openMenu"><Ellipsis :size="16" /></UIconButton></template></UMenu></div></template>
        <template #expanded="{ row }"><AccountDetails :account="row" @changed="refresh" @policy="policy = row" @inspect="kind => inspect(row, kind)" /></template>
        <template #empty><UEmpty v-if="filtered" :title="t('console.account.empty')" :hint="t('common.v4c80675db4')"><template #action><UButton size="sm" @click="clearFilters">{{ t('console.audit.reset') }}</UButton></template></UEmpty><UEmpty v-else :title="t('console.account.v335b23b6d3')" :hint="t('console.account.v974a935b9c')"><template #action><UButton variant="primary" size="sm" @click="creating = true">{{ t('console.account.create') }}</UButton></template></UEmpty></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.page.total ?? 0" :disabled="loading" /></template>
    </ListPanel>
    <AccountEditDialog :account="editing" @close="editing = null" @saved="refresh" />
    <AccountCreateDialog :open="creating" :reauth="reauth" @close="creating = false; if (focusTask) importOpen = true" @saved="refresh" @imported="id => { focusTask = id; refreshTasks() }" />
    <AccountBatchGroupsDialog :items="actionItems" :action="action" @close="actionItems = null" @saved="saved" />
    <AccountInspectDialog :account="inspecting" :kind="inspectKind" @close="inspecting = null" @changed="refresh" />
    <AccountQuotaPolicyDialog :account="policy" @close="policy = null" @saved="refresh" />
    <AccountProbeDialog :account="probing" @close="probing = null" />
    <ImportTasksDialog :open="importOpen" :focus-id="focusTask" @close="importOpen = false; refresh()" @retry="importOpen = false; reauth = null; creating = true" />
  </div>
</template>
<style scoped>
.acc__run { margin-left: 4px; min-width: 18px; height: 18px; padding: 0 5px; display: inline-grid; place-items: center; border-radius: var(--radius-pill); background: var(--accent); color: var(--accent-contrast); font-size: 11px; font-weight: 700; }
.acc__row { display: flex; align-items: center; gap: 10px; min-width: 0; }
.acc__id { display: grid; line-height: 1.35; min-width: 0; }
.acc__id span { font-size: var(--text-xs); overflow: hidden; text-overflow: ellipsis; }
.acc__recent { display: inline-grid; justify-items: end; gap: 2px; line-height: 1.3; font-variant-numeric: tabular-nums; }
.acc__recent b { font-weight: 600; }
.acc__recent .faint { font-size: var(--text-xs); }
.acc__recent .is-ok { color: var(--ok); }
.acc__recent .is-warn { color: var(--warn); }
.acc__recent .is-danger { color: var(--danger); }
.u-unknown { color: var(--text-3); cursor: pointer; }
</style>
