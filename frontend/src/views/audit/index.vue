<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { useTimeRange } from '@/composables/useTimeRange'
import { getTimeRange } from '@/api/modules/settings/system'
import { Search } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { UButton, UEmpty, UInput, UNotice, UPagination, USelect, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import RecordDialog from '@/patterns/RecordDialog.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import EnumChip from '@/domain/shared/EnumChip.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import { getAuditDetail, getAuditEvents } from '@/api/modules/audit'
import type { AuditResult, AuditSummary } from '@/api/modules/audit'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { i18n, t } from '@/i18n'
import { fmtDateTime } from '@/utils/format'

const { query: timeQuery, resourceKey } = useTimeRange()
const page = usePageState('audit.page', 1), pageSize = usePageState('audit.size', 20)
const target = ref<{ summary: AuditSummary, index: number, total: number } | null>(null)
const pendingPosition = ref<'first' | 'last' | null>(null)
usePageScope('audit', resourceKey, page)
const search = usePageState('audit.search', ''), category = usePageState('audit.category', ''), result = usePageState<'' | AuditResult>('audit.result', '')
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([searchQuery, category, result, pageSize, resourceKey], () => { page.value = 1; target.value = null; pendingPosition.value = null }, { flush: 'sync' })
const columns = computed<TableColumn[]>(() => [
  { key: 'createdAt', label: t('console.audit.fields.createdAt'), width: '180px', nowrap: true, kind: 'time' },
  { key: 'actorRef', label: t('console.audit.fields.actorRef'), width: '152px' },
  { key: 'clientIp', label: t('console.audit.fields.originIp'), width: '176px' },
  { key: 'action', label: t('console.audit.fields.action'), width: '184px' },
  { key: 'result', label: t('console.audit.fields.result'), width: '88px' },
  { key: 'entityKind', label: t('console.audit.fields.entityKind'), width: '104px', kind: 'tag' },
  { key: 'entityRef', label: t('console.audit.fields.entityRef'), width: '240px' },
])
const tones = { succeeded: 'ok', failed: 'danger', conflict: 'warn' } as const
const categoryTint: Record<string, string> = { provider_account: 'tint-blue', client_api_key: 'tint-purple', outbound_proxy: 'tint-green', account_group: 'tint-cyan', prompt_guard_candidate: 'tint-orange', prompt_guard_lock: 'tint-orange' }
function label(kind: 'categories' | 'actions' | 'actors' | 'changeFields' | 'values', value: string) {
  if (kind === 'actions' && /^http\.\d{3}$/.test(value)) return t('console.audit.httpFailure', { status: value.slice(5) })
  const key = 'console.audit.' + kind + '.' + value
  return i18n.global.te(key) ? t(key) : value
}
function actor(row: AuditSummary) {
  if (row.actorKind === 'anonymous' && row.attemptedUsername) return row.attemptedUsername
  // 只翻译身份类型；管理员名称及未知标识保留原值，完整审计标识仍可悬停核对。
  if (row.actorKind === 'admin_session' && row.actorRef.startsWith('admin:')) return row.actorRef.slice(6)
  if (['anonymous', 'admin_api_key', 'system'].includes(row.actorRef)) return label('actors', row.actorRef)
  return row.actorRef
}
// 全局唯一的设置对象没有可读标识；管理请求失败记录的是固定路由，按资源与动作翻译。
const singletonKinds = new Set(['runtime_settings', 'codex_privacy', 'backup_settings'])
const routeKinds: Record<string, string> = { accounts: 'provider_account', 'client-keys': 'client_api_key', proxies: 'outbound_proxy', 'account-groups': 'account_group', settings: 'runtime_settings', privacy: 'codex_privacy' }
/** 对象优先显示写入时的名称快照；没有快照的旧记录回退原始标识，原始标识可悬停或在详情中核对。 */
function entity(row: AuditSummary) {
  if (row.entityKind === 'admin_session' && row.entityRef === 'login') return label('actions', 'admin.login')
  if (row.entityLabel) return row.entityLabel
  if (singletonKinds.has(row.entityKind)) return '—'
  if (row.entityKind === 'admin_command') {
    const match = /^\/api\/admin\/([a-z-]+)\/([a-z-]+)$/.exec(row.entityRef)
    const kind = match ? routeKinds[match[1]!] : undefined, verb = match?.[2]!.replaceAll('-', '_')
    if (kind && verb && i18n.global.te('console.audit.actions.' + verb)) return label('categories', kind) + ' · ' + label('actions', verb)
  }
  return row.entityRef
}
const { data: bounds, loading: boundsLoading, pending: boundsPending, error: boundsError, refresh: refreshBounds } = useRemoteData(signal => getTimeRange(timeQuery.value, { signal, silent: true }), { cache: 'audit.bounds', key: resourceKey })
const { data, loading, pending: listPending, error, refresh } = useRemoteData(signal => {
  // 同一时间选择只解析一次；翻页、搜索和排序复用服务端边界。
  const params = { page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined, entityKind: category.value || undefined, result: result.value || undefined }
  if (!bounds.value) return Promise.resolve(null)
  return getAuditEvents({ ...params, start: bounds.value.start, end: bounds.value.end }, { signal, silent: true })
}, { cache: 'audit.records', key: () => JSON.stringify([resourceKey(), page.value, pageSize.value, searchQuery.value, category.value, result.value]), enabled: () => !boundsPending.value && !!bounds.value })
function open(row: AuditSummary) {
  const list = data.value!
  target.value = { summary: row, index: (page.value - 1) * pageSize.value + list.items.findIndex(item => item.id === row.id), total: list.total }
}
// 跨页时列表会先变化。序号和标题跟随最后一次成功的详情一起切换，关闭即清空。
const { data: displayed, loading: detailLoading, pending: detailPending, error: detailError, refresh: retryDetail } = useRemoteData(async signal => {
  const item = target.value
  if (!item) return null
  return { ...item, detail: await getAuditDetail(item.summary.id, { signal, silent: true }) }
}, { key: () => !!target.value })
const detail = computed(() => displayed.value?.detail)
const summary = computed(() => target.value?.summary)
const navigationError = computed(() => pendingPosition.value && !listPending.value && !boundsPending.value
  ? boundsError.value || error.value || t('console.recordUnavailable') : '')
const busy = computed(() => !!pendingPosition.value || listPending.value || detailPending.value || !!detailError.value)
function close() {
  const visible = displayed.value ?? target.value
  if (visible) page.value = Math.floor(visible.index / pageSize.value) + 1
  pendingPosition.value = null
  target.value = null
}
const facts = computed(() => {
  const row = detail.value
  if (!row) return []
  // 两列排布：成对的短字段在前，较长的标识独占一行放最后。
  // 对象显示名称与原始标识不同时，额外列出原始标识供核对。
  const keys = ['actorRef', 'actorKind', 'attemptedUsername', 'entityKind', 'entityRef', ...(entity(row) !== row.entityRef ? ['entityId'] : []), 'clientIp', 'sourceIp', 'ipSource', 'configRevision', 'requestId', 'id']
  return keys.map(key => ({
    key, label: t('console.audit.fields.' + key), value: key === 'entityId' ? row.entityRef : row[key as keyof typeof row],
    text: key === 'actorRef' ? actor(row) : key === 'actorKind' ? label('actors', row.actorKind) : key === 'entityKind' ? label('categories', row.entityKind) : key === 'entityRef' ? entity(row) : key === 'entityId' ? row.entityRef : key === 'ipSource' && row.ipSource === 'peer' ? t('console.audit.directPeer') : display(row[key as keyof typeof row]),
  }))
})
// 副标题只放时间；操作者、对象等在下方事件信息里各出现一次，不在副标题、摘要条和标签页间重复。
const dialogSubtitle = computed(() => {
  const row = detail.value ?? summary.value
  return row ? fmtDateTime(Date.parse(row.createdAt)) ?? '' : ''
})
const changes = computed(() => {
  const row = detail.value
  if (!row) return []
  return [...new Set([...Object.keys(row.beforeValues), ...Object.keys(row.afterValues)])].sort().map(field => ({ field, before: row.beforeValues[field], after: row.afterValues[field] }))
})
function display(value: unknown) {
  if (value === null || value === undefined) return t('common.values.unknown')
  if (typeof value === 'boolean') return t(value ? 'console.audit.yes' : 'console.audit.no')
  return typeof value === 'object' ? JSON.stringify(value, null, 2) : String(value)
}
function changeValue(field: string, value: unknown): string {
  if (typeof value === 'string') {
    const key = field + '.' + value
    const translated = label('values', key)
    return translated === key ? value : translated
  }
  return display(value)
}
function move(offset: number) {
  if (busy.value || !displayed.value || !data.value) return
  const position = data.value.items.findIndex(item => item.id === displayed.value!.summary.id)
  const next = data.value.items[position + offset]
  if (next) open(next)
  else if (offset < 0 && page.value > 1) { pendingPosition.value = 'last'; page.value-- }
  else if (offset > 0 && page.value * pageSize.value < data.value.total) { pendingPosition.value = 'first'; page.value++ }
}
watch([data, listPending], ([list, pending]) => {
  if (!pendingPosition.value || pending || error.value || !list) return
  const next = list.items[pendingPosition.value === 'last' ? list.items.length - 1 : 0]
  if (next) { pendingPosition.value = null; open(next) }
})
</script>

<template><div class="page-fill">
  <PageHeader :title="t('console.audit.title')" :description="t('console.audit.description')" />
  <UNotice v-if="error || boundsError" tone="danger">{{ error || boundsError }} <UButton @click="refreshBounds(); refresh()">{{ t('console.retry') }}</UButton></UNotice>
  <ListPanel><template #toolbar><ListToolbar><template #filters>
    <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.audit.v96dfe0a3b0')" :aria-label="t('console.audit.ve824b6c907')" maxlength="512" clearable><template #icon><Search :size="14" /></template></UInput>
    <USelect v-model="category" :options="[{ label: t('console.guard.allCategories'), value: '' }, ...(data?.entityKinds ?? []).map(value => ({ value, label: label('categories', value) }))]" :aria-label="t('console.guard.ruleFields.category')" />
    <USelect v-model="result" :options="['', 'succeeded', 'failed', 'conflict'].map(value => ({ value, label: t('console.audit.results.' + (value || 'all')) }))" :aria-label="t('console.audit.fields.result')" />
  </template></ListToolbar></template>
  <UTable :columns="columns" :rows="data?.items ?? []" :loading="loading || boundsLoading" @row-click="open">
    <template #cell-createdAt="{ row }"><span class="mono muted">{{ fmtDateTime(Date.parse(row.createdAt)) }}</span></template>
    <template #cell-actorRef="{ row }"><span :title="row.actorRef">{{ actor(row) }}</span><span v-if="row.actorKind === 'anonymous'" class="faint au__unauthenticated">{{ t('console.audit.unverified') }}</span></template>
    <template #cell-clientIp="{ row }"><CopyText v-if="row.clientIp || row.sourceIp" :text="row.clientIp ?? row.sourceIp!" @click.stop /><span v-else class="faint">—</span><span v-if="!row.clientIp && row.sourceIp" class="faint au__unauthenticated">{{ t('console.audit.peerOnly') }}</span></template>
    <template #cell-action="{ row }"><b :title="row.action">{{ label('actions', row.action) }}</b></template>
    <template #cell-entityKind="{ row }"><span v-if="categoryTint[row.entityKind]" class="au__cat" :class="categoryTint[row.entityKind]">{{ label('categories', row.entityKind) }}</span><EnumChip v-else :label="label('categories', row.entityKind)" /></template>
    <template #cell-entityRef="{ row }"><span :title="row.entityRef" :class="{ faint: entity(row) === '—' }">{{ entity(row) }}</span></template>
    <template #cell-result="{ row }"><StatusText :tone="tones[row.result]">{{ t('console.audit.results.' + row.result) }}</StatusText></template>
    <template #empty><UEmpty :title="t('console.audit.empty')" :hint="t('console.audit.noRecordsHint')" /></template>
  </UTable><template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="loading" /></template></ListPanel>
  <RecordDialog :open="!!target" :record-key="detail?.id" :title="label('actions', detail?.action ?? summary?.action ?? '')" :subtitle="dialogSubtitle" :index="displayed?.index ?? target?.index ?? 0" :total="displayed?.total ?? target?.total ?? 0" :busy="busy" size="lg" @close="close" @prev="move(-1)" @next="move(1)">
    <template #status><StatusText v-if="detail || summary" :tone="tones[(detail ?? summary)!.result]">{{ t('console.audit.results.' + (detail ?? summary)!.result) }}</StatusText></template>
    <!-- 审计详情内容少，单页显示：事件信息（两列）+ 变更内容；不用摘要条与标签页 -->
    <template #navigationError>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="boundsError ? refreshBounds() : refresh()">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="detailError" tone="danger">{{ detailError }} <UButton @click="retryDetail">{{ t('console.retry') }}</UButton></UNotice>
    </template>
    <template #main>
      <p v-if="detailLoading" class="faint">{{ t('console.loading') }}</p>
      <template v-if="detail">
        <dl class="au__facts">
          <div v-for="fact in facts" :key="fact.key" :class="{ 'is-wide': ['id', 'requestId'].includes(fact.key) }">
            <dt>{{ fact.label }}</dt>
            <dd><CopyText v-if="['id', 'requestId'].includes(fact.key)" :text="display(fact.value)" /><span v-else class="au__v" :title="display(fact.value)">{{ fact.text }}</span></dd>
          </div>
        </dl>
        <section class="au__changes">
          <h4>{{ t('console.audit.detailTabs.changes') }}<span v-if="changes.length" class="au__count">{{ changes.length }}</span></h4>
          <p v-if="!changes.length" class="faint">{{ t('console.audit.v304984912b') }}</p>
          <table v-else class="au__d">
            <thead><tr><th>{{ t('console.audit.changeHead.field') }}</th><th>{{ t('console.audit.changeHead.before') }}</th><th>{{ t('console.audit.changeHead.after') }}</th></tr></thead>
            <tbody><tr v-for="change in changes" :key="change.field"><th scope="row" :title="change.field">{{ label('changeFields', change.field) }}</th><td class="mono faint">{{ changeValue(change.field, change.before) }}</td><td class="mono">{{ changeValue(change.field, change.after) }}</td></tr></tbody>
          </table>
        </section>
      </template>
    </template>
    <template #footer><UButton @click="close">{{ t('console.close') }}</UButton></template>
  </RecordDialog>
</div></template>
<style scoped>
.au__unauthenticated { display: block; font-size: var(--text-xs); }
.au__cat { display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 600; white-space: nowrap; background: var(--tint-bg); color: var(--tint-fg); }
.au__d { width: 100%; border-collapse: collapse; table-layout: fixed; font-size: var(--text-sm); }
.au__d th, .au__d td { padding: 9px var(--space-3) 9px 0; border-bottom: 1px solid var(--line); text-align: left; vertical-align: top; }
.au__d thead th { padding-top: 0; color: var(--text-3); font-size: var(--text-xs); font-weight: 600; }
.au__d thead th:first-child { width: 30%; }
.au__d tbody th { font-weight: 600; color: var(--text); }
.au__d td { min-width: 0; overflow-wrap: anywhere; white-space: pre-wrap; }
.au__facts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-3) var(--space-5); margin: 0; padding: var(--space-4); border-radius: var(--radius-md); background: var(--surface-2); }
.au__facts > div { display: grid; gap: 2px; min-width: 0; }
.au__facts > div.is-wide { grid-column: 1 / -1; }
.au__facts dt { font-size: var(--text-xs); color: var(--text-3); }
.au__facts dd { display: flex; min-width: 0; margin: 0; font-size: var(--text-sm); color: var(--text); }
.au__v { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.au__changes h4 { margin: 0 0 var(--space-2); font-size: var(--fs-section); font-weight: 650; color: var(--text); }
.au__count { margin-left: 6px; font-weight: 500; color: var(--text-3); }
.au__changes > p { margin: 0; font-size: var(--text-sm); }

</style>
