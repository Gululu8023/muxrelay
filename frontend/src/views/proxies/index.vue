<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { useRoute } from 'vue-router'
import { Ellipsis, Pencil, Plus, Power, Search, Trash2, Wifi } from '@lucide/vue'
import { computed, onScopeDispose, ref, watch } from 'vue'
import { ACTION_TONE, UButton, UColumnSettings, UDialog, UEmpty, UIconButton, UInput, UMenu, UNotice, UPagination, UPopover, USelect, UTable, UUnlimited } from '@/ui'
import type { TableColumn } from '@/ui'
import EnumChip from '@/domain/shared/EnumChip.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import LinkedNamesPopover from '@/domain/shared/LinkedNamesPopover.vue'
import ProxyFormDialog from '@/domain/proxy/ProxyFormDialog.vue'
import { useProxyTasks } from '@/domain/proxy/useProxyTasks'
import ProxyAccountsDialog from '@/domain/proxy/ProxyAccountsDialog.vue'
import type { TestRow } from '@/domain/proxy/ProxyTestResults.vue'
import PageHeader from '@/layout/PageHeader.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { locationText as formatLocation } from '@/domain/proxy/locationText'
import EgressProbeDialog from '@/domain/proxy/EgressProbeDialog.vue'
import { useColumnVisibility } from '@/composables/useColumnVisibility'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useToast } from '@/composables/useToast'
import { deleteProxy, getProxies, getProxy, testProxy, updateProxy } from '@/api/modules/proxies'
import type { OutboundProxyRecord } from '@/api/modules/proxies'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, t, i18n } from '@/i18n'
import { fmtRelative } from '@/utils/format'

const toast = useToast()
const initialQ = useRoute().query.q
const search = usePageState('proxies.search', '')
if (typeof initialQ === 'string') search.value = initialQ
const enabledFilter = usePageState<'all' | 'on' | 'off'>('proxies.enabled', 'all')
const testFilter = usePageState<'all' | 'succeeded' | 'failed' | 'untested'>('proxies.test', 'all')
const page = usePageState('proxies.page', 1)
const pageSize = usePageState('proxies.size', 20)
usePageScope('proxies', () => typeof initialQ === 'string' ? initialQ : '', page)
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, enabledFilter, testFilter, pageSize], () => { page.value = 1 }, { flush: 'sync' })
const { data, loading, error, refresh } = useRemoteData(signal => getProxies({
  page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined,
  enabled: enabledFilter.value === 'all' ? undefined : enabledFilter.value === 'on',
  testStatus: testFilter.value === 'all' ? undefined : testFilter.value,
}, { signal, silent: true }), { cache: 'proxies', key: () => JSON.stringify([searchQuery.value, enabledFilter.value, testFilter.value, page.value, pageSize.value]) })
watch(data, value => {
  if (value && page.value > Math.max(1, value.page.totalPages)) page.value = Math.max(1, value.page.totalPages)
})
const rows = computed(() => data.value?.items ?? [])
// 跨页选择持有服务端返回的版本；旧版本由服务端拒绝，不静默覆盖并发修改。
const selection = ref(new Map<string, OutboundProxyRecord>())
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
const allColumns = computed<TableColumn[]>(() => [
  { key: 'name', label: t('console.proxy.name'), minWidth: '320px' },
  { key: 'enabled', label: t('console.proxy.status'), width: '92px' },
  { key: 'test', label: t('console.proxy.lastTest'), width: '190px' },
  { key: 'location', label: t('console.proxy.location'), width: '16%' },
  { key: 'accounts', label: t('console.proxy.accounts'), width: '90px', kind: 'number' },
  { key: 'wsLimit', label: t('console.proxy.wsLimit'), width: '84px', kind: 'number' },
  { key: 'actions', label: t('console.actions'), width: '152px', kind: 'actions' },
])
const { columns, options: columnOptions, toggle: toggleColumn, reset: resetColumns } = useColumnVisibility('proxies', () => allColumns.value, ['name', 'enabled', 'test', 'location', 'accounts', 'actions'], ['name'])
const enabledOptions = computed(() => [{ label: t('console.proxy.enabledAll'), value: 'all' }, { label: t('console.enabled'), value: 'on' }, { label: t('console.disabled'), value: 'off' }])
const testOptions = computed(() => [{ label: t('console.proxy.testAll'), value: 'all' }, { label: t('console.proxy.testOk'), value: 'succeeded' }, { label: t('console.proxy.testFailed'), value: 'failed' }, { label: t('console.proxy.untested'), value: 'untested' }])
const form = ref<{ open: boolean, proxy: OutboundProxyRecord | null }>({ open: false, proxy: null })
const linked = ref<OutboundProxyRecord | null>(null)
// original 为确认时看到的代理；冲突或结果未知后 proxy 换成最新版本，核对时两者对比
const action = ref<{ kind: 'delete' | 'toggle', proxy: OutboundProxyRecord, original: OutboundProxyRecord, enabled: boolean } | null>(null)
const egressOpen = ref(false)
// 按操作的目标状态（action.enabled）命名，核对最新数据后 proxy 可能被替换，不能用其当前状态推断
const actionTitle = computed(() => t(action.value?.kind === 'delete' ? 'console.delete' : action.value?.enabled ? 'console.proxy.enableTitle' : 'console.proxy.disableTitle'))
const saving = ref(false), actionBlocked = ref(false), actionChecked = ref(false), actionMissing = ref(false), actionIssue = ref<'conflict' | 'unknown'>('conflict')
const actionError = ref('')
// 最新版本已是目标结果（已删除或已是目标启停状态）时无需再操作，只需关闭并刷新列表
const actionSettled = computed(() => !!action.value && (action.value.kind === 'delete' ? actionMissing.value : actionChecked.value && action.value.proxy.enabled === action.value.enabled))
const proxyView = (proxy: OutboundProxyRecord) => ({ name: proxy.name, endpoint: proxy.endpoint, enabled: proxy.enabled })
const proxyLabels = computed(() => ({ name: t('console.proxy.v301c2350f4'), endpoint: t('console.proxy.host'), enabled: t('console.key.status') }))
const controller = new AbortController()
onScopeDispose(() => controller.abort())
const options = { signal: controller.signal, silent: true }
const cancelled = (cause: unknown) => controller.signal.aborted || (cause instanceof ApiError && cause.kind === 'cancelled')
const uncertain = (cause: unknown) => !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status))
function requestAction(kind: 'delete' | 'toggle', proxy: OutboundProxyRecord) {
  if (saving.value) return
  actionError.value = ''; actionBlocked.value = false; actionChecked.value = false; actionMissing.value = false
  action.value = { kind, proxy, original: proxy, enabled: !proxy.enabled }
}
async function checkAction() {
  if (!action.value || saving.value) return
  saving.value = true; actionChecked.value = false; actionMissing.value = false; actionError.value = ''
  try {
    const latest = await getProxy(action.value.proxy.id, options)
    if (!controller.signal.aborted) { action.value.proxy = latest; actionChecked.value = true }
  } catch (cause) {
    if (!cancelled(cause)) { actionMissing.value = cause instanceof ApiError && cause.status === 404; actionError.value = actionMissing.value ? '' : operationError(cause) }
  } finally { if (!controller.signal.aborted) saving.value = false }
}
// 冲突或结果未知时自动读取最新版本；核对后再次点击操作按钮即按最新版本执行，等同于确认已核对
watch(actionBlocked, value => { if (value && !actionChecked.value) void checkAction() })
function settleAction() { action.value = null; refresh() }
async function confirmAction() {
  if (actionBlocked.value && actionChecked.value && !saving.value) actionBlocked.value = false
  if (!action.value || saving.value || actionBlocked.value) return
  const { kind, proxy, enabled } = action.value
  saving.value = true; actionError.value = ''
  try {
    if (kind === 'delete') await deleteProxy({ id: proxy.id, revision: proxy.revision }, options)
    else await updateProxy({ id: proxy.id, revision: proxy.revision, name: proxy.name, enabled }, options)
    if (controller.signal.aborted) return
    selection.value.delete(proxy.id); action.value = null; refresh()
    toast.push(t(kind === 'delete' ? 'console.deleted' : 'console.saved'), 'success')
  } catch (cause) {
    if (!cancelled(cause)) { actionError.value = operationError(cause); actionIssue.value = cause instanceof ApiError && cause.status === 409 ? 'conflict' : 'unknown'; actionChecked.value = false; actionBlocked.value = uncertain(cause) }
  } finally { if (!controller.signal.aborted) saving.value = false }
}
const testRows = ref<TestRow[]>([])
const proxyTasks = useProxyTasks()
const testing = ref(false)
async function runTests(proxies: OutboundProxyRecord[]) {
  if (testing.value || !proxies.length) return
  testing.value = true
  testRows.value = proxies.map(proxy => ({ proxy, state: 'pending', ms: null }))
  const taskId = proxyTasks.start(testRows.value)
  let submitted = 0
  // 跨页选择分批提交；遇到未知结果或服务端停止标志后不发送剩余批次。
  try {
    for (let offset = 0; offset < proxies.length; offset += 100) {
      const batch = proxies.slice(offset, offset + 100)
      submitted = offset + batch.length
      for (let index = offset; index < submitted; index++) testRows.value[index] = { ...testRows.value[index]!, state: 'running' }
      proxyTasks.update(taskId, testRows.value)
      let stop = false
      try {
        const results = await testProxy(batch.map(proxy => ({ id: proxy.id, revision: proxy.revision, detectLocation: true })), options)
        if (controller.signal.aborted) return
        const mapped: TestRow[] = batch.map((proxy, i) => {
          const result = results[i]
          if (!result) { stop = true; return { proxy, state: 'unknown', ms: null, reason: t('console.unknownResult') } }
          if (result.status === 'skipped') { stop = true; return { proxy, state: 'skipped', ms: null } }
          if (result.status === 'failed') {
            if (result.httpStatus >= 500) stop = true
            return { proxy, state: 'failed', ms: null, reason: result.httpStatus === 409 ? t('console.conflict') : result.message }
          }
          selection.value.delete(proxy.id)
          const fact = result.data.lastTest
          if (!fact) stop = true
          return { proxy: result.data, state: fact ? fact.success ? 'ok' : 'failed' : 'unknown', ms: fact?.latencyMs ?? null, reason: fact?.message }
        })
        testRows.value.splice(offset, batch.length, ...mapped)
        proxyTasks.update(taskId, testRows.value)
      } catch (cause) {
        if (cancelled(cause)) return
        stop = true
        testRows.value.splice(offset, batch.length, ...batch.map(proxy => ({ proxy, state: uncertain(cause) ? 'unknown' as const : 'failed' as const, ms: null, reason: operationError(cause) })))
        proxyTasks.update(taskId, testRows.value)
      }
      if (stop) {
        for (let i = offset + batch.length; i < proxies.length; i++) testRows.value[i] = { proxy: proxies[i]!, state: 'skipped', ms: null }
        break
      }
    }
    refresh()
  } finally {
    // 页面离开时已发送批次的结果未知，尚未发送的条目未执行；取消不等于服务端失败。
    testRows.value = testRows.value.map((row, index) => ['pending', 'running'].includes(row.state) ? { ...row, state: index < submitted ? 'unknown' : 'skipped' } : row)
    proxyTasks.update(taskId, testRows.value)
    if (!controller.signal.aborted) testing.value = false
  }
}
function locationText(proxy: OutboundProxyRecord) {
  const detected = proxy.detectedLocation
  const location = proxy.autoLocation ? detected?.location : proxy.location
  if (!location) return t('console.proxy.noLocation')
  // 手工地名不能套用另一个出口的翻译；切换语言只改变展示，不回写位置配置。
  const sameLocation = detected && ['country', 'region', 'city', 'timezone'].every(key => location[key as keyof typeof location] === detected.location[key as keyof typeof location])
  return formatLocation(location, sameLocation ? detected.localizedNames[i18n.global.locale.value] : undefined)
}
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.nav.proxies')" :description="t('console.proxy.description')" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar>
        <template #filters>
          <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.proxy.search')" :aria-label="t('console.proxy.search')" clearable><template #icon><Search :size="14" /></template></UInput>
          <USelect v-model="enabledFilter" :options="enabledOptions" :aria-label="t('console.proxy.status')" />
          <USelect v-model="testFilter" :options="testOptions" :aria-label="t('console.proxy.lastTest')" />
        </template>
        <template #actions>
          <UColumnSettings :options="columnOptions" @toggle="toggleColumn" @reset="resetColumns" />
          <UButton @click="egressOpen = true"><template #icon><Wifi :size="15" /></template>{{ t('console.proxy.egressTest') }}</UButton>
          <UButton variant="primary" @click="form = { open: true, proxy: null }"><template #icon><Plus :size="15" /></template>{{ t('console.proxy.add') }}</UButton>
        </template>
      </ListToolbar></template>
      <template v-if="selection.size" #bulk><BulkBar :count="selection.size" @clear="selection.clear()"><UButton size="sm" :disabled="testing" @click="runTests([...selection.values()])">{{ t('console.proxy.testSelected') }}</UButton></BulkBar></template>
      <UTable :columns="columns" :rows="rows" :loading="loading" selectable row-tier="double" :selected="selected" :all-selected="allSelected" :some-selected="someSelected" :interactive="false" @toggle="toggle" @toggle-all="toggleAll">
        <template #cell-name="{ row }"><div class="px__id"><b>{{ row.name }}</b><div class="px__line"><span class="mono faint px__addr" :title="row.endpoint">{{ row.endpoint }}</span><EnumChip v-if="row.hasAuthentication" :label="t('console.proxy.authenticated')" /></div></div></template>
        <template #cell-enabled="{ row }"><StatusText :tone="row.enabled ? 'ok' : 'neutral'">{{ t(row.enabled ? 'console.enabled' : 'console.disabled') }}</StatusText></template>
        <template #cell-test="{ row }">
          <span v-if="!row.lastTest" class="faint">{{ t('console.proxy.untested') }}</span>
          <UPopover v-else>
            <template #trigger><div class="px__t"><b v-if="row.lastTest.success" class="mono">{{ formatNumber(row.lastTest.latencyMs) }}ms</b><StatusText v-else tone="danger">{{ t('console.failed') }}</StatusText><span class="faint">{{ row.lastTestAt ? fmtRelative(Date.parse(row.lastTestAt)) : '—' }}</span></div></template>
            <dl class="px__tip"><div><dt>{{ t('console.requests.columns.result') }}</dt><dd>{{ t(row.lastTest.success ? 'console.proxy.testOk' : 'console.proxy.testFailed') }}</dd></div><div><dt>{{ t('console.dashboard.tabs.latency') }}</dt><dd class="mono">{{ formatNumber(row.lastTest.latencyMs) }}ms</dd></div><div><dt>{{ t('console.proxy.location') }}</dt><dd>{{ locationText(row) }}</dd></div><div><dt>IPv4</dt><dd class="mono">{{ row.lastTest.exitIpv4 ?? '—' }}</dd></div><div><dt>IPv6</dt><dd class="mono">{{ row.lastTest.exitIpv6 ?? '—' }}</dd></div><div><dt>{{ t('console.proxy.v07c97746f5') }}</dt><dd class="mono">{{ formatDate(row.lastTestAt) }}</dd></div><div v-if="!row.lastTest.success"><dt>{{ t('console.proxy.vbb8c4e5583') }}</dt><dd>{{ row.lastTest.message }}</dd></div></dl>
          </UPopover>
        </template>
        <template #cell-location="{ row }"><span :title="locationText(row)">{{ locationText(row) }}</span></template>
        <template #cell-accounts="{ row }"><LinkedNamesPopover kind="proxy" :id="row.id" :count="row.accountCount" :title="t('console.proxy.boundAccounts')" @manage="linked = row" /></template>
        <template #cell-wsLimit="{ row }"><span v-if="row.maxWebsocketConnections" class="mono">{{ formatNumber(row.maxWebsocketConnections) }}</span><UUnlimited v-else /></template>
        <template #cell-actions="{ row }"><div class="row-actions" @click.stop>
          <UIconButton :label="t('console.test')" size="sm" :tone="ACTION_TONE.test" :disabled="testing" @click="runTests([row])"><Wifi :size="15" /></UIconButton>
          <UIconButton :label="t('console.edit')" size="sm" :tone="ACTION_TONE.edit" @click="form = { open: true, proxy: row }"><Pencil :size="15" /></UIconButton>
          <UIconButton :label="t(row.enabled ? 'console.disable' : 'console.enable')" size="sm" :tone="ACTION_TONE.toggle" @click="requestAction('toggle', row)"><Power :size="15" /></UIconButton>
          <UMenu :items="[{ key: 'delete', label: t('console.delete'), icon: Trash2, danger: true }]" @select="requestAction('delete', row)"><template #trigger="{ toggle: toggleMenu, open }"><UIconButton :label="t('console.actions')" size="sm" :pressed="open" @click="toggleMenu"><Ellipsis :size="16" /></UIconButton></template></UMenu>
        </div></template>
        <template #empty><UEmpty v-if="search || enabledFilter !== 'all' || testFilter !== 'all'" :title="t('console.proxy.v0d9c7ee426')" :hint="t('console.proxy.v84ca67a9a2')" /><UEmpty v-else :title="t('console.proxy.va0a1903351')" :hint="t('console.proxy.v299ed88ca6')"><template #action><UButton variant="primary" size="sm" @click="form = { open: true, proxy: null }">{{ t('console.proxy.add') }}</UButton></template></UEmpty></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.page.total ?? 0" :disabled="loading" /></template>
    </ListPanel>
    <EgressProbeDialog :open="egressOpen" @close="egressOpen = false" />
    <ProxyFormDialog :open="form.open" :proxy="form.proxy" @close="form.open = false" @saved="refresh" @test-created="runTests" />
    <ProxyAccountsDialog v-if="linked" :proxy="linked" @close="linked = null" @changed="refresh" />
    <UDialog :open="!!action" :title="actionTitle" size="sm" @close="!saving && (action = null)">
      <p>{{ t(action?.kind === 'delete' ? 'console.proxy.removeConfirm' : action?.enabled ? 'console.proxy.enableConfirm' : 'console.proxy.disableConfirm', { name: action?.proxy.name ?? '' }) }}</p>
      <UNotice tone="warn">{{ t(action?.kind === 'delete' || action?.proxy.enabled ? 'console.proxy.directWarning' : 'console.proxy.accountsWarning', { count: action?.proxy.accountCount ?? 0 }) }}</UNotice>
      <UNotice v-if="actionError && !actionBlocked" tone="danger">{{ actionError }}</UNotice>
      <ReconcilePanel v-if="actionBlocked && action" compact :notice="t(actionIssue === 'unknown' ? 'console.unknownResult' : 'console.conflict')" :loading="saving && !actionChecked" :error="actionError" :updated-at="actionChecked ? action.proxy.updatedAt : undefined" @retry="checkAction">
        <UNotice v-if="actionSettled" tone="ok">{{ t(action.kind === 'delete' ? 'console.proxy.alreadyDeleted' : 'console.proxy.alreadyApplied') }}</UNotice>
        <UNotice v-else-if="actionMissing" tone="warn">{{ t('console.proxy.notFound') }}</UNotice>
        <ConfigComparison v-else-if="actionChecked" :before="proxyView(action.original)" :after="proxyView(action.proxy)" :labels="proxyLabels" :before-label="t('console.reconcile.selected')" caption="" />
      </ReconcilePanel>
      <template #footer><template v-if="actionBlocked && actionSettled"><UButton variant="primary" @click="settleAction">{{ t('console.close') }}</UButton></template><template v-else><UButton :disabled="saving" @click="action = null">{{ t('console.cancel') }}</UButton><UButton :variant="action?.kind === 'toggle' && action.enabled ? 'primary' : 'danger'" :loading="saving" :disabled="actionBlocked && !actionChecked" @click="confirmAction">{{ actionTitle }}</UButton></template></template>
    </UDialog>
  </div>
</template>
<style scoped>
.px__id { display: grid; gap: 2px; min-width: 0; line-height: 1.35; }
.px__line { display: flex; align-items: center; gap: 8px; min-width: 0; font-size: var(--text-xs); }
.px__addr { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.px__tip { margin: 0; display: grid; gap: 6px; }
.px__tip div { display: grid; grid-template-columns: 64px 1fr; gap: 8px; }
.px__tip dt { color: var(--text-3); }
.px__tip dd { margin: 0; }
.px__acc { display: grid; gap: 4px; max-height: 220px; overflow: auto; }
.px__t { display: flex; align-items: center; gap: 8px; font-size: var(--text-xs); }
</style>
