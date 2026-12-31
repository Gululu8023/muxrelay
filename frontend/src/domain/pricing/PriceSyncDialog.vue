<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { UBadge, UButton, UCheckbox, UDialog, UEmpty, UInput, UNotice, UPagination } from '@/ui'
import { previewPricingSync, syncPricing } from '@/api/modules/pricing'
import type { PricingPreviewPage, PricingSyncPreview } from '@/api/modules/pricing'
import { operationError } from '@/utils/errors'
import { useToast } from '@/composables/useToast'
import { formatUsd, t } from '@/i18n'
const props = defineProps<{ open: boolean, provider?: string }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const { confirm } = useConfirm()
const data = ref<PricingPreviewPage | null>(null), page = ref(1), pageSize = ref(20), search = ref(''), query = ref(''), selected = ref<Record<string, { provider: string, model: string }>>({})
const loading = ref(false), busy = ref(false), error = ref(''), blocked = ref(false), revision = ref<number | null>(null)
// 旧预览仅供查看。读取失败后仍须重新取到当前查询的结果，才能选择或提交。
const locked = computed(() => busy.value || loading.value || blocked.value || !!error.value)
const displayedQuery = ref('')
let preview: PricingSyncPreview | undefined, controller: AbortController | undefined
const toast = useToast(), count = computed(() => Object.keys(selected.value).length)
const selectable = computed(() => data.value?.selectable ?? [])
const skippedModels = computed(() => {
  const source = data.value?.preview
  if (!source) return []
  const models = new Map<string, string>(), search = displayedQuery.value.trim().toLowerCase()
  // skipped 包含档位诊断；只列整模型无来源价格的项，完整 ID 的后缀和冒号保持原样。
  for (const diagnostic of source.skipped) {
    const key = diagnostic.split(': ', 1)[0]!, separator = key.indexOf('/')
    const provider = key.slice(0, separator), model = key.slice(separator + 1)
    if ((props.provider && provider !== props.provider) || !model.toLowerCase().includes(search)) continue
    if (Object.keys(source.prices[provider]?.[model]?.bands ?? {}).length) continue
    models.set(key, model)
  }
  return [...models.values()]
})
const allSelected = computed(() => selectable.value.length > 0 && selectable.value.every(row => !!selected.value[row.id]))
const someSelected = computed(() => selectable.value.some(row => !!selected.value[row.id]) && !allSelected.value)
function selectAll(value: boolean) {
  if (locked.value || selectable.value.length > 10_000) return
  selected.value = value ? Object.fromEntries(selectable.value.map(row => [row.id, { provider: row.provider, model: row.model }])) : {}
}
async function load() {
  if (!props.open || busy.value) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; loading.value = true; error.value = ''
  try {
    const result = await previewPricingSync({ query: { page: page.value, pageSize: pageSize.value, provider: props.provider, search: query.value || undefined }, preview }, { signal, silent: true })
    if (signal.aborted) return
    if (revision.value !== null && result.configRevision !== revision.value) { blocked.value = true; error.value = t('console.conflict') }
    else revision.value = result.configRevision
    preview = result.preview; data.value = result; displayedQuery.value = query.value
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
async function restart() {
  if (busy.value) return
  // 确认期间可能已开始提交，作答后再检查一次。
  if (count.value && (!await confirm(t('console.pricing.restartPreview')) || busy.value)) return
  preview = undefined; selected.value = {}; revision.value = null; blocked.value = false
  if (page.value !== 1) page.value = 1
  else void load()
}
watch(query, () => { selected.value = {}; page.value = 1 }, { flush: 'sync' })
watch(() => props.open, open => {
  controller?.abort(); busy.value = false; loading.value = false; blocked.value = false; data.value = null; preview = undefined; revision.value = null; selected.value = {}; error.value = ''
  if (open) { page.value = 1; query.value = ''; search.value = '' }
}, { flush: 'sync' })
// 打开、搜索和分页在同一轮只发一个预览请求，不能在重置条件时重复获取来源。
watch([page, pageSize, query, () => props.open], () => { if (props.open) void load() })
function pick(id: string, provider: string, model: string, value: boolean) {
  if (locked.value || (value && count.value >= 10_000)) return
  if (value) selected.value[id] = { provider, model }; else delete selected.value[id]
}
async function canClose() { return !busy.value && (!count.value || await confirm(t('console.pricing.unsavedSelection'))) }
async function close() { if (await canClose()) emit('close') }
onBeforeRouteLeave(() => !props.open || canClose())
onScopeDispose(() => controller?.abort())
async function apply() {
  if (!preview || revision.value === null || locked.value || !count.value) return
  busy.value = true; error.value = ''; controller?.abort(); controller = new AbortController(); const signal = controller.signal
  const models: Record<string, string[]> = {}
  for (const value of Object.values(selected.value)) (models[value.provider] ??= []).push(value.model)
  try {
    await syncPricing({ configRevision: revision.value, preview, models }, { signal, silent: true })
    if (!signal.aborted) { toast.push(t('console.pricing.syncConfirmed'), 'success'); emit('saved'); emit('close') }
  } catch (cause) { if (!signal.aborted) { error.value = operationError(cause); blocked.value = true } }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <UDialog :open="open" :title="t('console.pricing.sync')" :description="t('console.pricing.syncHint')" size="md" @close="close">
    <UNotice v-if="error" tone="danger">{{ error }} <UButton v-if="!blocked" @click="load()">{{ t('console.retry') }}</UButton></UNotice><UNotice v-if="blocked" tone="warn">{{ t('console.pricing.syncRecheck') }}</UNotice>
    <div class="toolbar"><UInput v-model="search" :disabled="busy" :placeholder="t('console.pricing.search')" :aria-label="t('console.pricing.search')" @keyup.enter="!busy && (query = search.trim())" /><UButton :disabled="busy" @click="query = search.trim()">{{ t('console.guard.applyFilters') }}</UButton><UButton :disabled="busy" :loading="loading" @click="restart">{{ t('console.pricing.freshPreview') }}</UButton></div>
    <div v-if="data" class="pr__selection"><span class="pr__selectall" @click="selectAll(!allSelected)"><UCheckbox :model-value="allSelected" :indeterminate="someSelected" :label="t('console.pricing.selectAll')" :disabled="locked || !selectable.length || selectable.length > 10000" @update:model-value="selectAll" />{{ t('console.pricing.selectAll') }}</span><span class="faint">{{ t('console.pricing.selectionCount', { count, total: selectable.length }) }}</span><UButton size="sm" variant="ghost" :disabled="locked || !count" @click="selected = {}">{{ t('console.pricing.clearSelection') }}</UButton></div>
    <p v-if="selectable.length > 10000" class="faint">{{ t('console.pricing.selectionLimit') }}</p>
    <p v-if="loading && !data" class="faint">{{ t('console.loading') }}</p><UEmpty v-else-if="data && !data.items.length" :title="t('console.pricing.noDifferences')" />
    <ul class="pr__diff"><li v-for="row in data?.items ?? []" :key="row.id" :class="{ 'is-keep': row.hasOverride }">
      <UCheckbox :model-value="!!selected[row.id]" :label="row.model" :disabled="locked" @update:model-value="value => pick(row.id, row.provider, row.model, value)" />
      <span class="mono" :title="row.provider + ' / ' + row.model">{{ row.model }}<small class="faint pr__kind">{{ t('console.pricing.syncKinds.' + (!row.before ? 'add' : !row.after ? 'remove' : 'update')) }}</small></span><span class="faint">{{ t('console.pricing.prices.input') }}</span><span class="mono">{{ row.before ? formatUsd(row.before.bands.standard?.input ?? null, 'exact') : t('console.pricing.notSynced') }} → {{ row.after ? formatUsd(row.after.bands.standard?.input ?? null, 'exact') : t('console.pricing.removeSource') }}</span><UBadge v-if="row.hasOverride" tone="accent">{{ t('console.pricing.keepOverride') }}</UBadge>
      <details class="pr__details"><summary>{{ t('console.pricing.allBands') }}</summary><ConfigComparison kind="pricing" mono :before="row.before" :after="row.after" :before-label="t('console.comparison.current')" :after-label="t('console.comparison.incoming')" /></details>
    </li></ul>
    <UPagination :page="data?.page ?? page" :page-size="data?.pageSize ?? pageSize" :total="data?.total ?? 0" :disabled="locked" @update:page="page = $event" @update:page-size="pageSize = $event" />
    <details v-if="skippedModels.length"><summary>{{ t('console.pricing.skippedModels', { count: skippedModels.length }) }}</summary><pre>{{ skippedModels.join('\n') }}</pre></details>
    <template #footer><UButton :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton><UButton variant="primary" :loading="busy" :disabled="!count || locked" @click="apply">{{ t('console.pricing.applySync', { count }) }}</UButton></template>
  </UDialog>
</template>
<style scoped>
/* 弹窗正文固定最大高度、内部滚动 */
.pr__body { max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
.pr__ph { display: inline-block; width: 28px; height: 28px; }
.pr__sync { font-size: var(--text-xs); }
.pr__m { display: flex; align-items: center; gap: 8px; }
.pr__old { margin-right: 6px; color: var(--text-3); text-decoration: line-through; font-size: var(--text-xs); }
.pr__n { margin-top: var(--space-3); }
.pr__diff { margin: 0; padding: 0; list-style: none; }
.pr__diff li { display: grid; grid-template-columns: auto 1fr auto auto auto; align-items: center; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.pr__diff li.is-keep { opacity: 0.7; }
.pr__selection { display: flex; align-items: center; gap: 12px; margin-bottom: 12px; }
.pr__selectall { display: flex; align-items: center; gap: 8px; cursor: pointer; }
.pr__selection > button { margin-left: auto; }
.pr__kind { display: block; font-family: var(--font-sans); }
.toolbar { display: flex; gap: 8px; margin-bottom: 12px; }.comparison { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }.pr__details { grid-column: 2 / -1; } summary { width: fit-content; cursor: pointer; } pre { max-height: 240px; overflow: auto; font-size: var(--text-xs); }
</style>
