<script setup lang="ts">
import { computed, nextTick, onScopeDispose, ref, watch } from 'vue'
import { Search } from '@lucide/vue'
import { quality, type HistoryPage, type Project, type Run } from '@/api/modules/quality'
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { useTaskState } from '@/composables/useTaskState'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { formatDate, t } from '@/i18n'
import { UBadge, UButton, UDialog, UEmpty, UInput, UNotice, UPagination, USelect, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import ArtThumb from './ArtThumb.vue'
import { topicOf } from './drawing'
import { PROJECTS, accountName, failureText, identity, metaOf, projectName, projectOf, summaryOf } from './present'
import RecordDetail from './RecordDetail.vue'

/**
 * 一行是一次检测中的一个账号，按时间倒序显示全部记录。点击后在弹窗内查看详情，返回时列表仍在原处，主页面不受影响。
 * 关闭后保留筛选与页码。传入 focus 时直接打开该记录。
 */
const props = defineProps<{ open: boolean, focus?: Run }>()
const emit = defineEmits<{ close: [], reuse: [run: Run, stillViewing: () => boolean] }>()
const GROUPS = { good: 'stable', drawn: 'drawn', retest: 'retest', baseline: 'baseline', open: 'unknown,failed,interrupted,cancelled', live: 'running,queued' }
type Group = '' | keyof typeof GROUPS
const tray = useTaskState()
const search = ref(''), { query, submit } = useDebouncedSearch(search)
const project = ref<'' | Project>(''), group = ref<Group>(''), page = ref(1), pageSize = ref(20)
const viewing = ref<Run>(), data = ref<HistoryPage>(), loading = ref(false), error = ref('')
// 详情翻到相邻一页时的方向，新一页读取后打开其中第一条或最后一条
let revision = 0, turning = 0
async function refresh(quiet = false) {
  const current = ++revision
  if (!quiet) loading.value = true
  try {
    const next = await quality.history({
      module: project.value || undefined, search: query.value.trim() || undefined,
      verdict: group.value ? GROUPS[group.value] : undefined, offset: (page.value - 1) * pageSize.value, limit: pageSize.value,
    })
    if (current !== revision) return
    data.value = next
    error.value = ''
    if (turning && viewing.value) viewing.value = next.items.at(turning > 0 ? 0 : -1) ?? viewing.value
    turning = 0
    if (!next.items.length && page.value > 1) page.value = Math.max(1, Math.ceil(next.total / pageSize.value))
  } catch (e) { if (current === revision) { error.value = failureText(e); turning = 0 } }
  finally { if (current === revision) loading.value = false }
}
watch([query, project, group, pageSize], () => { page.value = 1 }, { flush: 'sync' })
watch([query, project, group, page, pageSize], () => { if (props.open) void refresh() })
watch(tray.checks, (now, previous) => { if (props.open && (now.length || previous.length)) void refresh(true) })
onScopeDispose(() => { revision++ })

const rows = computed(() => (data.value?.items ?? []).map(run => ({ id: run.id, run, result: summaryOf(run), value: valueOf(run) })))
function valueOf(run: Run) {
  if (run.module === 'dubias') return { main: identity(run).actual ?? summaryOf(run).score, sub: '' }
  if (run.module === 'drawing') { const topic = topicOf(run.prompt ?? ''); return { main: topic === 'custom' ? run.prompt ?? '' : t('quality.topic.' + topic), sub: '' } }
  const { score } = summaryOf(run)
  return { main: score, sub: score && run.outcome?.baseline != null ? t('quality.scoresBase', { n: run.outcome.baseline }) : '' }
}

const index = computed(() => data.value?.items.findIndex(r => r.id === viewing.value?.id) ?? -1)
// 不在当前列表中的记录（由任务列表打开）没有上一条和下一条。
const at = computed(() => index.value < 0 ? 0 : (page.value - 1) * pageSize.value + index.value + 1)
watch([() => props.open, () => props.focus], ([open, focus]) => {
  turning = 0
  viewing.value = open ? focus : undefined
  if (open) void refresh(!!data.value)
}, { immediate: true })
function step(by: number) {
  if (turning) return
  const next = data.value?.items[index.value + by]
  if (next) { viewing.value = next; return }
  turning = by
  page.value += by
}
function reuse(run: Run) {
  // 校验返回前允许关闭弹窗或翻到另一条记录，迟到的复测不能覆盖当前操作。
  emit('reuse', run, () => props.open && viewing.value?.id === run.id)
}
const listEl = ref<HTMLElement>()
function back() { const row = index.value; turning = 0; viewing.value = undefined; void nextTick(() => listEl.value?.querySelectorAll<HTMLElement>('tbody tr')[row]?.scrollIntoView({ block: 'nearest' })) }
const columns = computed<TableColumn[]>(() => [
  { key: 'time', label: t('quality.time'), width: '170px', nowrap: true }, { key: 'account', label: t('quality.account'), width: '160px' }, { key: 'model', label: t('quality.model'), width: '210px' },
  { key: 'project', label: t('quality.item'), width: '150px' }, { key: 'value', label: t('quality.outcome'), width: '190px' }, { key: 'verdict', label: t('quality.verdict'), width: '130px' },
])
</script>

<template>
  <UDialog :open="open" size="doc" :title="viewing ? `${accountName(viewing)} · ${projectName(viewing.module)}` : t('quality.records')" :description="viewing ? metaOf(viewing) : t('quality.recordsHint')" @close="emit('close')">
    <div class="qr__stage">
      <RecordDetail v-if="viewing" :key="viewing.id" :run="viewing" :name="accountName(viewing)" :at="at" :total="data?.total ?? 0" @back="back" @step="step" @reuse="reuse" />
      <!-- 查看详情时只隐藏列表，保留滚动位置 -->
      <div ref="listEl" class="qr" :class="{ 'is-away': viewing }">
        <div class="qr__bar">
          <UInput v-model="search" type="search" :placeholder="t('quality.search')" :aria-label="t('quality.search')" clearable @keydown.enter="submit"><template #icon><Search :size="14" /></template></UInput>
          <USelect v-model="project" :options="[{ value: '' as const, label: t('quality.allProjects') }, ...PROJECTS.map(m => ({ value: m.key, label: t(m.name) }))]" :aria-label="t('quality.item')" />
          <USelect v-model="group" :options="(['', ...Object.keys(GROUPS)] as Group[]).map(value => ({ value, label: t('quality.group.' + (value || 'all')) }))" :aria-label="t('quality.verdict')" />
        </div>
        <UNotice v-if="error" tone="danger">{{ error }}<template #actions><UButton size="sm" @click="refresh()">{{ t('console.retry') }}</UButton></template></UNotice>
        <UTable :columns="columns" :rows="rows" :loading="loading" row-height="48px" @row-click="viewing = $event.run">
          <template #cell-time="{ row }"><span class="qr__time">{{ formatDate(row.run.createdAt) }}</span></template>
          <template #cell-account="{ row }"><span class="qr__line"><ProviderMark :provider="row.run.provider" :label="false" :size="18" /><b :title="accountName(row.run)">{{ accountName(row.run) }}</b></span></template>
          <template #cell-model="{ row }"><span class="qr__line" :title="metaOf(row.run)"><b>{{ row.run.model }}</b><small v-if="row.run.effort">{{ row.run.effort }}</small></span></template>
          <template #cell-project="{ row }"><span class="qr__line"><component :is="projectOf(row.run.module).icon" :size="15" />{{ projectName(row.run.module) }}</span></template>
          <template #cell-value="{ row }"><span class="qr__line"><ArtThumb v-if="row.run.module === 'drawing'" :run="row.run" :label="row.value.main" /><b v-if="row.value.main" :title="row.value.main" :class="{ 'is-bad': row.result.verdict === 'retest' }">{{ row.value.main }}</b><small v-else>—</small><small v-if="row.value.sub">{{ row.value.sub }}</small></span></template>
          <template #cell-verdict="{ row }"><UBadge :tone="row.result.tone">{{ row.result.label }}</UBadge></template>
          <template #empty><UEmpty v-if="!error" :title="t(query || project || group ? 'quality.noMatch' : 'quality.empty')" /></template>
        </UTable>
        <UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" />
      </div>
    </div>
  </UDialog>
</template>

<style scoped>
.qr { --table-edge: 8px; display: grid; grid-template-rows: auto minmax(0, 1fr) auto; gap: 12px; min-height: 0; } .qr:has(> .u-notice) { grid-template-rows: auto auto minmax(0, 1fr) auto; } .qr.is-away { visibility: hidden; }
.qr__stage { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); height: 720px; max-height: calc(85vh - 110px); } .qr__stage > * { grid-area: 1 / 1; min-width: 0; }
.qr__bar { display: flex; flex-wrap: wrap; gap: 8px; } .qr__bar :deep(.u-input) { flex: 1; min-width: 180px; } .qr__bar :deep(.u-select) { flex: none; width: 150px; }
.qr__line { display: inline-flex; align-items: center; gap: 8px; max-width: 100%; } .qr__line b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-variant-numeric: tabular-nums; } .qr__line small { flex: none; color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; } .qr__line svg { flex: none; color: var(--text-3); } .is-bad { color: var(--warn); }
.qr__time { color: var(--text-2); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
</style>
