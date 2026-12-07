<script setup lang="ts">
import { Download } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { UButton, UEmpty, UNotice, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import RecordDialog from '@/patterns/RecordDialog.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import { getDiagnosticsDownloadUrl, getOpsErrors } from '@/api/modules/usage'
import type { UsageRangeQuery } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { requestEnumLabel } from './requestColumns'
import { t } from '@/i18n'
import { fmtDateTime } from '@/utils/format'

/**
 * 网关错误：没有对应模型请求记录的运维事件（入口鉴权 / 解码失败、执行前拒绝、后台任务失败）。
 * 作为请求记录「结果」筛选的一项嵌在同一列表面板里：时间、平台、搜索与分页由父级提供，
 * 后端搜索只匹配错误 ID、请求 ID、上游请求 ID 与错误码。
 */
const props = defineProps<{ query: UsageRangeQuery, search: string }>()
const page = defineModel<number>('page', { required: true }), pageSize = defineModel<number>('pageSize', { required: true })
const emit = defineEmits<{ total: [value: number | undefined] }>()
const selectedId = ref<string | null>(null)
watch([() => props.query, () => props.search], () => { selectedId.value = null })
const { data, loading, error, refresh } = useRemoteData(signal => getOpsErrors({ ...props.query, search: props.search.trim() || undefined, currentPage: page.value, pageSize: pageSize.value }, { signal, silent: true }))
watch(() => data.value?.total, total => emit('total', total), { immediate: true })
const rows = computed(() => data.value?.items ?? [])
const columns = computed<TableColumn[]>(() => [
  { key: 'createdAt', label: t('console.requests.columns.time'), width: '172px', kind: 'time', nowrap: true },
  { key: 'status', label: t('console.requests.columns.result'), width: '80px' },
  { key: 'error', label: t('console.requests.columns.error'), minWidth: '320px' },
  { key: 'route', label: t('console.portal.route'), width: '220px' },
  { key: 'key', label: t('console.requests.columns.key'), width: '140px' },
  { key: 'account', label: t('console.requests.columns.account'), width: '160px' },
])
const failure = (value: string) => requestEnumLabel('failureKinds', value)

// 详情：沿用记录弹窗的翻条头部，内容少，单页显示事实、错误信息与受控详情
const position = computed(() => rows.value.findIndex(row => row.id === selectedId.value))
const current = computed(() => rows.value[position.value] ?? null)
// 诊断包由服务端按附件返回并重新脱敏；用链接下载，沿用当前会话 Cookie
function download(errorId: string) { const link = document.createElement('a'); link.href = getDiagnosticsDownloadUrl({ errorId }); link.click() }
function move(offset: number) { const next = rows.value[position.value + offset]; if (next) selectedId.value = next.id }
const facts = computed(() => {
  const row = current.value
  return row ? [
    { label: t('console.requests.errorSource'), value: row.metadata.source, mono: true },
    { label: t('console.portal.route'), value: row.route, mono: true },
    { label: 'HTTP', value: [row.clientStatusCode, row.upstreamStatusCode].filter(code => code != null).join(' / ') || null, mono: true },
    { label: t('console.requests.errorCode'), value: row.providerErrorCode, mono: true },
    { label: t('console.requests.columns.key'), value: row.clientApiKeyName },
    { label: t('console.requests.columns.account'), value: row.accountName ?? row.accountEmail },
    { label: t('console.requests.columns.model'), value: row.model, mono: true },
    { label: t('console.requests.columns.ip'), value: row.clientIp, mono: true },
    { label: t('console.requests.columns.id'), value: row.requestId, mono: true, wide: true },
    { label: 'ID', value: row.id, mono: true, wide: true },
  ] : []
})
</script>

<template>
  <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
  <UTable :columns="columns" :rows="rows" :loading="loading" @row-click="row => selectedId = row.id">
    <template #cell-createdAt="{ row }"><span class="mono muted">{{ fmtDateTime(Date.parse(row.createdAt)) }}</span></template>
    <template #cell-status="{ row }"><StatusText tone="danger"><span class="mono">{{ row.clientStatusCode ?? '—' }}</span></StatusText></template>
    <template #cell-error="{ row }"><span class="ge__err"><b>{{ failure(row.failureClass) }}</b><span class="ge__msg" :title="row.message">{{ row.message }}</span></span></template>
    <template #cell-route="{ row }"><span class="mono muted" :title="row.route">{{ row.route }}</span></template>
    <template #cell-key="{ row }">{{ row.clientApiKeyName ?? '—' }}</template>
    <template #cell-account="{ row }"><span :title="row.accountEmail ?? undefined">{{ row.accountName ?? row.accountEmail ?? '—' }}</span></template>
    <template #empty><UEmpty :title="t('console.requests.gatewayErrorsEmpty')" /></template>
  </UTable>

  <RecordDialog :open="!!current" :title="current ? failure(current.failureClass) : ''" :subtitle="current ? fmtDateTime(Date.parse(current.createdAt)) ?? '' : ''" :index="(page - 1) * pageSize + Math.max(position, 0)" :total="data?.total ?? 0" size="lg" @close="selectedId = null" @prev="move(-1)" @next="move(1)">
    <template #status><StatusText v-if="current" tone="danger">{{ current.clientStatusCode ?? current.upstreamStatusCode ?? '—' }}</StatusText></template>
    <template #main>
      <template v-if="current">
        <p class="ge__message">{{ current.message }}</p>
        <dl class="ge__facts">
          <div v-for="fact in facts" :key="fact.label" :class="{ 'is-wide': fact.wide }"><dt>{{ fact.label }}</dt><dd :class="{ mono: fact.mono }">{{ fact.value ?? '—' }}</dd></div>
        </dl>
        <section v-if="current.errorDetails"><h4 class="ge__h">{{ t('console.requests.errorDetails') }}</h4><pre class="ge__pre">{{ current.errorDetails }}</pre></section>
      </template>
    </template>
    <template #footer>
      <UButton v-if="current" @click="download(current.id)"><template #icon><Download :size="14" /></template>{{ t('console.requests.vdd883ecf72') }}</UButton>
      <UButton @click="selectedId = null">{{ t('console.close') }}</UButton>
    </template>
  </RecordDialog>
</template>

<style scoped>
.ge__err { display: flex; align-items: baseline; gap: var(--space-2); min-width: 0; }
.ge__err b { flex: none; font-weight: 600; }
.ge__msg { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); font-size: var(--text-sm); }
.ge__message { margin: 0; font-size: var(--text-md); line-height: 1.5; }
.ge__facts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-3) var(--space-5); margin: 0; padding: var(--space-4); border-radius: var(--radius-md); background: var(--surface-2); }
.ge__facts div { display: grid; gap: 2px; min-width: 0; }
.ge__facts .is-wide { grid-column: 1 / -1; }
.ge__facts dt { font-size: var(--text-xs); color: var(--text-3); }
.ge__facts dd { margin: 0; font-size: var(--text-sm); overflow-wrap: anywhere; }
.ge__h { margin: 0 0 var(--space-2); font-size: var(--fs-section); font-weight: 650; }
.ge__pre { margin: 0; max-height: 280px; overflow: auto; padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); font-family: var(--font-mono); font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
