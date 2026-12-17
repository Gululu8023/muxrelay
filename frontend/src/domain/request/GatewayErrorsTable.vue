<script setup lang="ts">
import { Download } from '@lucide/vue'
import { computed, watch } from 'vue'
import { UButton, UEmpty, UNotice, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import RecordDialog from '@/patterns/RecordDialog.vue'
import PanelSection from '@/patterns/PanelSection.vue'
import DetailList from '@/patterns/DetailList.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import RequestFailure from './RequestFailure.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import { getDiagnosticsDownloadUrl, getOpsErrors } from '@/api/modules/usage'
import type { UsageRangeQuery } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { requestAccountLabel, requestEnumLabel } from './requestColumns'
import { useRequestNavigation } from './useUsageDetails'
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
const { data: resultPage, loading, error, refresh } = useRemoteData(signal => getOpsErrors({ ...props.query, search: props.search.trim() || undefined, currentPage: page.value, pageSize: pageSize.value }, { signal, silent: true }))
const { list: data, selection, navigating, navigationError, open, close, reset, move, retry } =
  useRequestNavigation(page, pageSize, resultPage, error, refresh)
watch([() => props.query, () => props.search, pageSize], reset)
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

// 详情：与请求详情同一结构——失败原因、上下文，追踪信息与错误详情默认折叠；没有值的字段不显示
const current = computed(() => selection.value?.row)
// 诊断包由服务端按附件返回并重新脱敏；用链接下载，沿用当前会话 Cookie
function download(errorId: string) { const link = document.createElement('a'); link.href = getDiagnosticsDownloadUrl({ errorId }); link.click() }
const facts = computed(() => {
  const row = current.value
  return row ? [
    { label: t('console.requests.errorSource'), value: row.metadata.source, mono: true },
    { label: t('console.requests.errorCode'), value: row.providerErrorCode, mono: true },
    // 客户端状态码已在标题旁；只有上游另有状态码时才列出
    { label: t('console.requests.upstreamStatus'), value: row.upstreamStatusCode == null ? null : String(row.upstreamStatusCode), mono: true },
    { label: t('console.portal.route'), value: row.route, mono: true },
    { label: t('console.requests.columns.key'), value: row.clientApiKeyName },
    { label: t('console.requests.columns.account'), value: requestAccountLabel(row) },
    { label: t('console.requests.columns.model'), value: row.model, mono: true },
    { label: t('console.requests.columns.ip'), value: row.clientIp, mono: true },
  ].filter(fact => fact.value) : []
})
const trace = computed(() => current.value ? [
  { label: t('console.requests.columns.id'), value: current.value.requestId },
  { label: t('console.requests.errorId'), value: current.value.id },
].filter((item): item is { label: string, value: string } => !!item.value) : [])
</script>

<template>
  <UNotice v-if="error && !navigating" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
  <UTable :columns="columns" :rows="rows" :loading="loading && !navigating" @row-click="open">
    <template #cell-createdAt="{ row }"><span class="mono muted">{{ fmtDateTime(Date.parse(row.createdAt)) }}</span></template>
    <template #cell-status="{ row }"><StatusText tone="danger"><span class="mono">{{ row.clientStatusCode ?? '—' }}</span></StatusText></template>
    <template #cell-error="{ row }"><span class="ge__err"><b>{{ failure(row.failureClass) }}</b><span class="ge__msg" :title="row.message">{{ row.message }}</span></span></template>
    <template #cell-route="{ row }"><span class="mono muted" :title="row.route">{{ row.route }}</span></template>
    <template #cell-key="{ row }">{{ row.clientApiKeyName ?? '—' }}</template>
    <template #cell-account="{ row }"><span :title="row.accountEmail?.trim() || undefined">{{ requestAccountLabel(row) ?? '—' }}</span></template>
    <template #empty><UEmpty :title="t('console.requests.gatewayErrorsEmpty')" /></template>
  </UTable>

  <RecordDialog :open="!!current" :record-key="current?.id" :title="current ? failure(current.failureClass) : ''" :subtitle="current ? fmtDateTime(Date.parse(current.createdAt)) ?? '' : ''" :index="selection?.index ?? 0" :total="selection?.list.total ?? 0" :busy="navigating" size="lg" @close="close" @prev="move(-1)" @next="move(1)">
    <template #status><StatusText v-if="current" tone="danger">{{ current.clientStatusCode ?? current.upstreamStatusCode ?? '—' }}</StatusText></template>
    <template #navigationError><UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="retry">{{ t('console.retry') }}</UButton></UNotice></template>
    <template #main>
      <template v-if="current">
        <div :key="current.id" class="ge" :inert="navigating">
          <PanelSection :title="t('console.requests.failureReason')"><RequestFailure :title="failure(current.failureClass)" :message="current.message" /></PanelSection>
          <PanelSection v-if="facts.length" :title="t('console.requests.context')">
            <DetailList :items="facts"><template #default="{ index: i }"><span :class="{ mono: facts[i]!.mono }">{{ facts[i]!.value }}</span></template></DetailList>
          </PanelSection>
          <details v-if="trace.length" class="ge__fold"><summary>{{ t('console.requests.traceInfo') }}</summary><DetailList :items="trace"><template #default="{ index: i }"><CopyText :text="trace[i]!.value" /></template></DetailList></details>
          <details v-if="current.errorDetails" class="ge__fold"><summary>{{ t('console.requests.errorDetails') }}</summary><pre class="ge__pre">{{ current.errorDetails }}</pre></details>
        </div>
      </template>
    </template>
    <template #footer>
      <UButton v-if="current" :disabled="navigating" @click="download(current.id)"><template #icon><Download :size="14" /></template>{{ t('console.requests.vdd883ecf72') }}</UButton>
      <UButton @click="close">{{ t('console.close') }}</UButton>
    </template>
  </RecordDialog>
</template>

<style scoped>
.ge__err { display: flex; align-items: baseline; gap: var(--space-2); min-width: 0; }
.ge__err b { flex: none; font-weight: 600; }
.ge__msg { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); font-size: var(--text-sm); }
.ge { display: grid; gap: var(--space-5); min-width: 0; }
/* 折叠区与请求详情、审查详情同一样式 */
.ge__fold summary { cursor: pointer; color: var(--text-2); font-size: var(--fs-section); font-weight: var(--fw-title); }
.ge__fold[open] summary { margin-bottom: var(--space-2); }
.ge__pre { margin: 0; max-height: 280px; overflow: auto; padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); font-family: var(--font-mono); font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
