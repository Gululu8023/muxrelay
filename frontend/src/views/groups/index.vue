<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { Layers, Bot, BotOff, Ellipsis, Image as ImageIcon, ImageOff, ListChecks, ListFilter, Pencil, Plus, Power, Search, Trash2, TriangleAlert, Zap, ZapOff } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { ACTION_TONE, UButton, UColumnSettings, UDialog, UEmpty, UIconButton, UInput, UMenu, UNotice, UPagination, UPopover, USelect, UTable, UUnlimited } from '@/ui'
import type { MenuItem, TableColumn } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import { inkOnColor } from '@/domain/shared/tint'
import { useTheme } from '@/theme/useTheme'
import LinkedNamesPopover from '@/domain/shared/LinkedNamesPopover.vue'
import GroupFormDialog from '@/domain/group/GroupFormDialog.vue'
import GroupBatchDialog from '@/domain/group/GroupBatchDialog.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { useColumnVisibility } from '@/composables/useColumnVisibility'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageState } from '@/composables/usePageCache'
import { useToast } from '@/composables/useToast'
import { ApiError } from '@/api/request'
import { deleteAccountGroup, disableAccountGroup, enableAccountGroup, getAccountGroup, getAccountGroups } from '@/api/modules/groups'
import type { AccountGroup } from '@/api/modules/groups'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'

const toast = useToast()
const { config: theme } = useTheme()
const search = usePageState('groups.search', ''), status = usePageState<'all' | 'enabled' | 'disabled'>('groups.status', 'all')
const page = usePageState('groups.page', 1), pageSize = usePageState('groups.size', 20)
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, status, pageSize], () => { page.value = 1 }, { flush: 'sync' })
const { data, loading, error, refresh } = useRemoteData(signal => getAccountGroups({
  page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined,
  enabled: status.value === 'all' ? undefined : status.value === 'enabled',
}, { signal, silent: true }), { cache: 'groups', key: () => JSON.stringify([searchQuery.value, status.value, page.value, pageSize.value]) })
watch(data, value => { if (value && page.value > Math.max(1, value.page.totalPages)) page.value = Math.max(1, value.page.totalPages) })
const rows = computed(() => data.value?.items ?? [])
const selection = ref(new Map<string, AccountGroup>())
const selected = computed(() => new Set(selection.value.keys()))
const allSelected = computed(() => rows.value.length > 0 && rows.value.every(row => selection.value.has(row.id)))
const someSelected = computed(() => rows.value.some(row => selection.value.has(row.id)))
function toggle(id: string) {
  if (!selection.value.delete(id)) selection.value.set(id, rows.value.find(row => row.id === id)!)
}
function toggleAll() {
  const remove = allSelected.value
  for (const row of rows.value) { if (remove) selection.value.delete(row.id); else selection.value.set(row.id, row) }
}
const statusOptions = computed(() => [
  { value: 'all', label: t('console.group.allStatus') },
  { value: 'enabled', label: t('console.enabled') }, { value: 'disabled', label: t('console.disabled') },
])
const allColumns = computed<TableColumn[]>(() => [
  { key: 'name', label: t('console.group.name'), minWidth: '240px' },
  { key: 'enabled', label: t('console.group.status'), width: '96px' },
  { key: 'policy', label: t('console.group.policy'), width: '130px' },
  { key: 'accounts', label: t('console.group.accounts'), width: '110px', kind: 'number' },
  { key: 'slots', label: t('console.group.slots'), width: '100px', kind: 'number' },
  { key: 'usage', label: t('console.group.cost'), width: '150px', kind: 'number' },
  { key: 'keys', label: t('console.group.keys'), width: '80px', kind: 'number' },
  { key: 'createdAt', label: t('console.group.createdAt'), width: '190px', kind: 'time' },
  { key: 'updatedAt', label: t('console.group.updatedAt'), width: '190px', kind: 'time' },
  { key: 'actions', label: t('console.actions'), width: '120px', kind: 'actions' },
])
const { columns, options: columnOptions, toggle: toggleColumn, reset: resetColumns } = useColumnVisibility('groups', () => allColumns.value, ['name', 'enabled', 'policy', 'accounts', 'slots', 'usage', 'keys', 'actions'], ['name'])
const form = ref<{ open: boolean, group: AccountGroup | null }>({ open: false, group: null })
/**
 * 请求权限图标的四种状态：on 开启/允许（强调色，与表单开关的开启色一致）；default 跟随全局默认（信息色，
 * 实际是否生效取决于全局设置，不能画成开或关）；off 关闭/禁止（Off 图标 + 淡灰）；limited 部分允许（过滤图标 + 警告色）。
 */
type PolicyState = 'on' | 'default' | 'off' | 'limited'
function policySlots(group: AccountGroup) {
  const state = (allowed: boolean): PolicyState => allowed ? 'on' : 'off'
  const onOff = (allowed: boolean) => t(allowed ? 'console.enabled' : 'console.disabled')
  const fast: PolicyState = group.fastMode === 'enabled' || group.fastMode === 'ultrafast' ? 'on' : group.fastMode === 'disabled' ? 'off' : 'default'
  const models: PolicyState = group.modelAccess.mode === 'all' ? 'on' : 'limited'
  return [
    { key: 'fast', state: fast, icon: fast === 'off' ? ZapOff : Zap, label: t('console.group.fastLabel') + ': ' + t('console.group.fast.' + group.fastMode) },
    { key: 'image', state: state(group.allowImageGeneration), icon: group.allowImageGeneration ? ImageIcon : ImageOff, label: t('console.group.image') + ': ' + onOff(group.allowImageGeneration) },
    { key: 'sub', state: state(group.allowSubagents), icon: group.allowSubagents ? Bot : BotOff, label: t('console.group.subagents') + ': ' + onOff(group.allowSubagents) },
    { key: 'models', state: models, icon: models === 'on' ? ListChecks : ListFilter, label: t('console.group.modelAccess') + ': ' + t('console.group.access.' + group.modelAccess.mode) },
  ]
}
const menu = (group: AccountGroup): MenuItem[] => [{ key: 'delete', label: t(group.clientKeyCount ? 'console.group.deleteBlocked' : 'console.delete'), icon: Trash2, danger: true, disabled: group.clientKeyCount > 0 }]
const pending = ref<{ kind: 'delete' | 'toggle', groups: AccountGroup[], targetEnabled: boolean } | null>(null)
const busy = ref(false)
type Outcome = { id: string, name: string, state: 'pending' | 'success' | 'failed' | 'skipped' | 'unknown', message?: string }
const outcomes = ref<Outcome[]>([])
const actionError = ref(''), fresh = ref<AccountGroup | null>(null)
// 冲突或结果未知时进入核对：自动读取最新版本并对比，读取失败可重试；其他明确失败只显示原因
const review = ref<'conflict' | 'unknown' | null>(null), readError = ref('')
const groupView = (group: AccountGroup) => ({ name: group.name, enabled: group.enabled, clientKeyCount: group.clientKeyCount })
const groupLabels = computed(() => ({ name: t('console.group.name'), enabled: t('console.key.status'), clientKeyCount: t('console.group.keys') }))
// 批量操作走 GroupBatchDialog（显式目标状态、跳过不适用项）；本页确认弹窗只处理单行启停与删除。
const batch = ref<{ action: 'edit' | 'enable' | 'disable' | 'delete', groups: AccountGroup[] } | null>(null)
function batchSaved(ids: string[]) { for (const id of ids) selection.value.delete(id); refresh() }
function requestAction(kind: 'delete' | 'toggle', groups: AccountGroup[]) {
  // 固定用户点击时的启停目标。结果未知后只更新版本，不按最新状态反向操作。
  actionError.value = ''; fresh.value = null; review.value = null; readError.value = ''; pending.value = { kind, groups, targetEnabled: !groups[0]!.enabled }
}
watch(review, value => { if (value && !fresh.value) void checkLatest() })
async function checkLatest() {
  const group = pending.value?.groups[0]
  if (!group || busy.value) return
  busy.value = true; fresh.value = null; readError.value = ''
  try {
    const record = await getAccountGroup(group.id, { silent: true })
    // 最新版本已是目标状态时操作已生效，直接结束
    if (pending.value?.kind === 'toggle' && record.enabled === pending.value.targetEnabled) {
      selection.value.delete(record.id); pending.value = null; refresh()
      toast.push(t('console.reconcile.applied'), 'success')
    } else fresh.value = record
  }
  catch (cause) {
    if (pending.value?.kind === 'delete' && cause instanceof ApiError && cause.status === 404) {
      selection.value.delete(group.id); pending.value = null; refresh()
      toast.push(t('console.deleted'), 'success')
    } else readError.value = operationError(cause)
  }
  finally { busy.value = false }
}
async function confirm() {
  // 核对过最新版本后再次确认，即以最新版本为底稿执行
  if (pending.value && review.value && fresh.value && !busy.value) { pending.value.groups = [fresh.value]; fresh.value = null; review.value = null; actionError.value = '' }
  if (!pending.value || busy.value || actionError.value || review.value) return
  const { kind, groups, targetEnabled } = pending.value
  busy.value = true
  outcomes.value = groups.map(group => ({ id: group.id, name: group.name, state: 'pending' }))
  let stopped = false
  for (const [index, group] of groups.entries()) {
    const row = outcomes.value[index]!
    if (stopped) { row.state = 'skipped'; continue }
    try {
      const command = { id: group.id, expectedUpdatedAt: group.updatedAt }
      if (kind === 'delete') await deleteAccountGroup(command, { silent: true })
      else await (targetEnabled ? enableAccountGroup : disableAccountGroup)(command, { silent: true })
      row.state = 'success'; selection.value.delete(group.id)
    }
    catch (cause) {
      row.message = operationError(cause)
      const knownRejection = cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408
      row.state = knownRejection ? 'failed' : 'unknown'
      // 无法确定服务端是否已提交时停止后续操作，不自动重放未知结果。
      if (!knownRejection) stopped = true
      if (groups.length === 1) {
        if (cause instanceof ApiError && cause.status === 409) review.value = 'conflict'
        else if (!knownRejection) review.value = 'unknown'
        else actionError.value = row.message
      }
    }
  }
  busy.value = false; refresh()
  if (!actionError.value && !review.value) { pending.value = null; toast.push(t(kind === 'delete' ? 'console.deleted' : 'console.saved'), 'success') }
}
function saved() {
  if (form.value.group) selection.value.delete(form.value.group.id)
  refresh()
}
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.nav.groups')" :description="t('console.group.pageHint')" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar>
        <template #filters><UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.group.search')" :aria-label="t('console.group.search')" clearable><template #icon><Search :size="14" /></template></UInput><USelect v-model="status" :options="statusOptions" :aria-label="t('console.group.status')" /></template>
        <template #actions><UColumnSettings :options="columnOptions" @toggle="toggleColumn" @reset="resetColumns" /><UButton variant="primary" @click="form = { open: true, group: null }"><template #icon><Plus :size="15" /></template>{{ t('console.group.create') }}</UButton></template>
      </ListToolbar></template>
      <template v-if="selection.size" #bulk><BulkBar :count="selection.size" @clear="selection.clear()"><UButton v-for="action in (['edit', 'enable', 'disable', 'delete'] as const)" :key="action" size="sm" :variant="action === 'delete' ? 'danger' : 'secondary'" :disabled="busy" @click="batch = { action, groups: [...selection.values()] }">{{ t('console.group.batch.actions.' + action) }}</UButton></BulkBar></template>
      <UTable :columns="columns" :rows="rows" :loading="loading" selectable row-tier="double" :row-dim="row => !row.enabled" :selected="selected" :all-selected="allSelected" :some-selected="someSelected" @toggle="toggle" @toggle-all="toggleAll" :interactive="false">
        <template #cell-name="{ row }"><div class="gp__row"><span class="gp__mark" :class="`is-ink-${inkOnColor(row.color, theme.mode)}`" :style="{ '--g': row.color }" aria-hidden="true"><Layers :size="16" :stroke-width="2.2" /></span><div class="gp__name"><span class="gp__title">{{ row.name }}</span><span class="faint">{{ row.description }}</span></div></div></template>
        <template #cell-enabled="{ row }"><StatusText :tone="row.enabled ? 'ok' : 'neutral'">{{ t(row.enabled ? 'console.enabled' : 'console.disabled') }}</StatusText></template>
        <template #cell-policy="{ row }"><UPopover>
          <template #trigger><span class="gp__policy"><component :is="p.icon" v-for="p in policySlots(row)" :key="p.key" :size="15" :class="`is-${p.state}`" :aria-label="p.label" /></span></template>
          <dl class="gp__tip">
            <div><dt>{{ t('console.group.fastLabel') }}</dt><dd>{{ t('console.group.fast.' + row.fastMode) }}</dd></div>
            <div><dt>{{ t('console.group.image') }}</dt><dd>{{ t(row.allowImageGeneration ? 'console.enabled' : 'console.disabled') }}</dd></div>
            <div><dt>{{ t('console.group.subagents') }}</dt><dd>{{ t(row.allowSubagents ? 'console.enabled' : 'console.disabled') }}</dd></div>
            <div><dt>{{ t('console.group.modelAccess') }}</dt><dd>{{ t('console.group.access.' + row.modelAccess.mode) }} {{ row.modelAccess.models.join(', ') }}</dd></div>
          </dl>
        </UPopover></template>
        <template #cell-accounts="{ row }"><UPopover>
          <template #trigger><span class="gp__cnt mono"><span v-if="row.accountSummary.limited > 0" class="is-warnc" :title="t('console.group.limited')"><TriangleAlert :size="12" />{{ formatNumber(row.accountSummary.limited) }}</span><span><b>{{ formatNumber(row.accountSummary.available) }}</b><span class="faint"> / {{ formatNumber(row.accountSummary.total) }}</span></span></span></template>
          <dl class="gp__tip"><div><dt>{{ t('console.group.limited') }}</dt><dd>{{ formatNumber(row.accountSummary.limited) }}</dd></div><div v-for="(count, provider) in row.providerCounts" :key="provider"><dt>{{ provider }}</dt><dd>{{ formatNumber(count) }}</dd></div></dl>
        </UPopover></template>
        <template #cell-slots="{ row }"><span class="mono" :title="t('console.group.slotsHint')"><b>{{ row.capacity.usedSlots === null ? t('console.unknown') : formatNumber(row.capacity.usedSlots) }}</b> / <UUnlimited v-if="row.capacity.totalSlots === null" /><span v-else>{{ formatNumber(row.capacity.totalSlots) }}</span></span></template>
        <template #cell-usage="{ row }"><div class="gp__usage mono" :title="t('console.group.costHint')">
          <span><i class="faint">{{ t('console.group.today') }}</i>{{ formatUsd(row.usage.todayUsd) }}<small v-if="row.usage.todayUnknownCount" class="is-warnc" :title="t('console.group.costUnknown', { count: row.usage.todayUnknownCount })">†</small><small v-if="row.usage.todayContributionCount" :title="t('console.group.costContributions', { count: row.usage.todayContributionCount })">‡</small></span>
          <span><i class="faint">{{ t('console.group.retained') }}</i>{{ formatUsd(row.usage.retainedTotalUsd) }}<small v-if="row.usage.retainedUnknownCount" class="is-warnc" :title="t('console.group.costUnknown', { count: row.usage.retainedUnknownCount })">†</small><small v-if="row.usage.retainedContributionCount" :title="t('console.group.costContributions', { count: row.usage.retainedContributionCount })">‡</small></span>
        </div></template>
        <template #cell-keys="{ row }"><LinkedNamesPopover kind="group" :id="row.id" :count="row.clientKeyCount" :title="t('console.group.boundKeys')" /></template>
        <template #cell-createdAt="{ row }"><span class="mono">{{ formatDate(row.createdAt) }}</span></template><template #cell-updatedAt="{ row }"><span class="mono">{{ formatDate(row.updatedAt) }}</span></template>
        <template #cell-actions="{ row }"><div class="row-actions" @click.stop>
          <UIconButton :label="t('console.edit')" size="sm" :tone="ACTION_TONE.edit" @click="form = { open: true, group: row }"><Pencil :size="15" /></UIconButton>
          <UIconButton :label="t(row.enabled ? 'console.disable' : 'console.enable')" size="sm" :tone="ACTION_TONE.toggle" @click="requestAction('toggle', [row])"><Power :size="15" /></UIconButton>
          <UMenu :items="menu(row)" @select="requestAction('delete', [row])"><template #trigger="{ toggle: toggleMenu, open }"><UIconButton :label="t('console.actions')" size="sm" :pressed="open" @click="toggleMenu"><Ellipsis :size="16" /></UIconButton></template></UMenu>
        </div></template>
        <template #empty><UEmpty v-if="search || status !== 'all'" :title="t('console.group.v36aa7cfa41')" :hint="t('common.vc7334e90d4')" /><UEmpty v-else :title="t('console.group.vfd6dd16bd1')" :hint="t('console.group.v6bbdc36c2d')"><template #action><UButton variant="primary" size="sm" @click="form = { open: true, group: null }">{{ t('console.group.create') }}</UButton></template></UEmpty></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.page.total ?? 0" /></template>
    </ListPanel>
    <GroupFormDialog :open="form.open" :group="form.group" :neighbors="rows" @close="form.open = false" @saved="saved" />
    <UDialog :open="!!pending" :title="t(pending?.kind === 'delete' ? 'console.delete' : 'console.group.status')" @close="!busy && (pending = null)">
      <p>{{ pending?.groups.map(group => group.name).join(', ') }}</p>
      <UNotice tone="warn">{{ t(pending?.kind === 'delete' ? 'console.group.deleteHint' : 'console.group.toggleHint') }}</UNotice>
      <UNotice v-if="actionError" tone="danger">{{ actionError }}</UNotice>
      <ReconcilePanel v-if="review && pending" compact :notice="t(review === 'unknown' ? 'console.unknownResult' : 'console.conflict')" :loading="busy && !fresh" :error="readError" :updated-at="fresh?.updatedAt" @retry="checkLatest">
        <ConfigComparison v-if="fresh" :before="groupView(pending.groups[0]!)" :after="groupView(fresh)" :labels="groupLabels" :before-label="t('console.reconcile.selected')" caption="" />
      </ReconcilePanel>
      <template #footer><UButton :disabled="busy" @click="pending = null">{{ t('console.cancel') }}</UButton><UButton variant="danger" :loading="busy" :disabled="!!actionError || (!!review && !fresh) || (pending?.kind === 'delete' && (fresh ?? pending.groups[0])!.clientKeyCount > 0)" @click="confirm">{{ t('console.confirm') }}</UButton></template>
    </UDialog>
    <GroupBatchDialog :items="batch?.groups ?? null" :action="batch?.action ?? 'edit'" @close="batch = null" @saved="batchSaved" />
  </div>
</template>

<style scoped>
.gp__row { display: flex; align-items: center; gap: 10px; min-width: 0; }
.gp__name { display: grid; min-width: 0; line-height: 1.35; }
.gp__name .faint { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); }
.gp__title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
/* 分组标识：与账号头像同规格（32px，横跨名称与说明两行），只用在分组管理的名称列；
   其他列表里分组是附属信息，仍用小色块（GroupSwatches）。底色与各处色块一致，按保存的颜色（含透明度）原样显示；
   颜色可任意取，图标墨色按合成后的亮度在深色/白色间切换（inkOnColor），任何颜色下都看得清 */
.gp__mark { display: inline-grid; place-items: center; flex: none; width: 32px; height: 32px; border-radius: var(--radius-md); background: var(--g); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 8%); }
.gp__mark.is-ink-dark { color: rgb(11 13 18 / 72%); }
.gp__mark.is-ink-light { color: rgb(255 255 255 / 92%); }
.gp__policy { display: inline-flex; align-items: center; gap: 10px; }
/* 状态见 policySlots：只有真正关闭才是淡灰；跟随默认用信息色，避免被读成禁用 */
.gp__policy .is-on { color: var(--accent-text); }
.gp__policy .is-default { color: var(--info); }
.gp__policy .is-off { color: var(--text-3); opacity: 0.45; }
.gp__policy .is-limited { color: var(--warn); }
.gp__tip { margin: 0; display: grid; gap: 6px; }
.gp__tip div { display: grid; grid-template-columns: 64px 1fr; gap: 8px; }
.gp__tip dt { color: var(--text-3); }
.gp__tip dd { margin: 0; }
.gp__keys { display: grid; gap: 4px; }
.gp__cnt { display: inline-flex; align-items: center; gap: 10px; }
.gp__cnt span { display: inline-flex; align-items: center; gap: 3px; }
.gp__cnt b, .mono b { font-weight: 600; }
.is-warnc { color: var(--warn); }
.gp__usage { display: inline-grid; gap: 2px; line-height: 1.35; font-size: var(--text-sm); }
.gp__usage span { display: flex; justify-content: flex-end; gap: 8px; }
.gp__usage i { font-style: normal; font-size: var(--text-xs); }
</style>
