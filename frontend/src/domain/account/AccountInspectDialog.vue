<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { Download, RefreshCw, Search } from '@lucide/vue'
import { UButton, UDialog, UEmpty, UInput, UNotice, UPagination, USkeleton, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { getAccountModels, refreshAccountModels, getAccountModelCatalog, getAccountConcurrency } from '@/api/modules/accounts'
import AccountProfileDialog from './AccountProfileDialog.vue'
import AccountQuotaDialog from './AccountQuotaDialog.vue'
import AccountResetCardDialog from './AccountResetCardDialog.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import { accountLabel } from './accountLabel'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, t } from '@/i18n'
import { fmtRelative } from '@/utils/format'
const props = defineProps<{ account: Account | null, kind: 'models' | 'profile' | 'forecast' | 'credits' | 'concurrency' }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const page = ref(1), busy = ref(false), error = ref(''), search = ref('')
let controller = new AbortController()
watch([() => props.account, () => props.kind], () => { controller.abort(); controller = new AbortController(); page.value = 1; busy.value = false; error.value = ''; search.value = '' })
onScopeDispose(() => controller.abort())
const { data: models, error: modelError, pending: modelsPending } = useRemoteData(signal => props.account && props.kind === 'models'
  ? getAccountModels({ accountId: props.account.id }, { signal, silent: true })
  : Promise.resolve(null), { key: () => props.kind === 'models' ? props.account?.id : null })
const modelList = computed(() => models.value?.models ?? [])
const catalogMeta = computed(() => {
  if (!models.value) return undefined
  const count = t('console.account.modelCatalog.count', { count: formatNumber(modelList.value.length) })
  const at = models.value.observedAt
  return at ? count + ' · ' + t('console.account.modelCatalog.observedAt', { time: fmtRelative(Date.parse(at)) ?? formatDate(at) }) : count
})
const capitalize = (word: string) => word.charAt(0).toUpperCase() + word.slice(1)
/**
 * 按 ID 推算模型系列，仅用于分组展示，不参与路由或计费：
 * gpt-5.1-codex → GPT-5，gpt-realtime-1.5 → GPT Realtime，claude-sonnet-4-5 → Claude Sonnet，o4-mini → o4，其余取首段。
 * 推算可能不准，但每个模型都会落在某一组里，不会丢失。
 */
function modelFamily(id: string) {
  const parts = id.toLowerCase().split(/[-_]/), [head = '', next = ''] = parts
  if (head === 'gpt' && next) {
    const version = /^(\d+)([a-z]*)/.exec(next)
    return version ? `GPT-${version[1]}${version[2]}` : `GPT ${capitalize(next)}`
  }
  if (head === 'claude') {
    const tier = parts.find(part => ['opus', 'sonnet', 'haiku'].includes(part))
    return tier ? `Claude ${capitalize(tier)}` : 'Claude'
  }
  if (parts.includes('embedding')) return 'Embedding'
  if (parts.includes('moderation')) return 'Moderation'
  return /^o\d/.test(head) ? head : capitalize(head)
}
// 先按 ID 与名称本地过滤（不区分大小写），再分组。系列大小按完整目录计算，搜索时分组不跳动；
// 只有一个模型的系列并入「其他」（name 为 null），排在最后，组内与组间按自然顺序排列。
const modelGroups = computed(() => {
  const keyword = search.value.trim().toLowerCase()
  const sizes = new Map<string, number>()
  for (const model of modelList.value) sizes.set(modelFamily(model.id), (sizes.get(modelFamily(model.id)) ?? 0) + 1)
  const groups = new Map<string | null, typeof modelList.value>()
  for (const model of modelList.value) {
    if (keyword && !model.id.toLowerCase().includes(keyword) && !model.label.toLowerCase().includes(keyword)) continue
    const family = modelFamily(model.id), name = (sizes.get(family) ?? 0) > 1 ? family : null
    groups.set(name, [...groups.get(name) ?? [], model])
  }
  const natural = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true })
  return [...groups].map(([name, items]) => ({ name, models: [...items].sort((a, b) => natural(a.id, b.id)) }))
    .sort((a, b) => a.name === null ? 1 : b.name === null ? -1 : natural(a.name, b.name))
})
const { data: concurrency, error: concurrencyError, loading, pending, refresh: readConcurrency } = useRemoteData(async signal => {
  if (!props.account || props.kind !== 'concurrency') return null
  const result = await getAccountConcurrency({ accountId: props.account.id, page: page.value, pageSize: 20 }, { signal, silent: true })
  // 并发请求可能在翻页期间结束。越界时先切到有效页，让旧查询失效，避免展示空的末页。
  const last = Math.max(1, Math.ceil(result.total / result.pageSize))
  if (!signal.aborted && result.page > last) page.value = last
  return result
}, { key: () => props.kind === 'concurrency' ? props.account?.id : null })
const columns = computed<TableColumn[]>(() => [{ key: 'requestId', label: t('console.account.requestId') }, { key: 'clientKeyName', label: t('console.account.clientKey') }, { key: 'model', label: t('console.account.models') }, { key: 'startedAt', label: t('console.account.startedAt') }])
async function action(kind: 'refreshModels' | 'catalog') {
  if (!props.account || busy.value) return
  busy.value = true; error.value = ''; const signal = controller.signal, accountId = props.account.id
  try {
    if (kind === 'refreshModels') {
      // 刷新响应就是这次采集的目录，避免二次读取失败时丢掉已成功的结果。
      const result = await refreshAccountModels({ accountId }, { signal, silent: true })
      if (signal.aborted) return
      models.value = result
      modelError.value = ''
    } else {
      const value = await getAccountModelCatalog({ accountId }, { signal, silent: true })
      if (signal.aborted) return
      const url = URL.createObjectURL(new Blob([JSON.stringify(value.catalog, null, 2)], { type: 'application/json' }))
      const link = document.createElement('a'); link.href = url; link.download = 'model-catalog.json'; link.click(); URL.revokeObjectURL(url)
    }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <AccountProfileDialog v-if="kind === 'profile'" :account="account" @close="emit('changed'); emit('close')" />
  <AccountQuotaDialog v-else-if="kind === 'forecast'" :account="account" @close="emit('close')" />
  <AccountResetCardDialog v-else-if="kind === 'credits'" :account="account" @close="emit('close')" @changed="emit('changed')" />
  <UDialog v-else :open="!!account" :title="kind === 'concurrency' ? t('console.account.liveRequests') : t('console.account.' + kind) + ' · ' + accountLabel(account)" :description="kind === 'models' ? catalogMeta : undefined" size="lg" :stable="kind === 'concurrency'" @close="!busy && emit('close')">
    <UNotice v-if="kind !== 'models' && (error || concurrencyError)" tone="danger">{{ error || concurrencyError }}</UNotice>
    <div v-if="kind === 'models'" class="ai__catalog">
      <div class="ai__bar">
        <UInput v-model="search" class="ai__search" :placeholder="t('console.account.modelCatalog.search')" :aria-label="t('console.account.modelCatalog.search')" mono clearable><template #icon><Search :size="14" /></template></UInput>
        <UButton size="sm" :loading="busy" :disabled="modelsPending" @click="action('refreshModels')"><template #icon><RefreshCw :size="14" /></template>{{ t('console.refresh') }}</UButton>
        <UButton v-if="account?.provider === 'openai' && account.authenticationKind === 'oauth'" size="sm" :disabled="busy" @click="action('catalog')"><template #icon><Download :size="14" /></template>{{ t('console.account.downloadCatalog') }}</UButton>
      </div>
      <UNotice v-if="error || modelError" tone="danger">{{ error || modelError }}</UNotice>
      <div v-if="modelsPending && !models" class="ai__grid"><USkeleton v-for="i in 9" :key="i" height="36px" /></div>
      <!-- 查询失败且没有旧数据时只保留错误提示，不再叠加「还没有数据」的空状态 -->
      <template v-else-if="models || !modelError">
        <UEmpty v-if="!modelList.length" :title="t('console.account.modelCatalog.empty')" :hint="t('console.account.modelCatalog.emptyHint')" />
        <UEmpty v-else-if="!modelGroups.length" :title="t('console.account.modelCatalog.noMatch')" />
        <div v-else class="ai__groups">
          <section v-for="group in modelGroups" :key="group.name ?? ''" class="ai__group">
            <h5>{{ group.name ?? t('console.account.modelCatalog.other') }}</h5>
            <!-- 只显示调用时使用的 ID（上游展示名仍可搜索）；点击复制完整值，长 ID 换行显示不截断 -->
            <ul class="ai__grid"><li v-for="model in group.models" :key="model.id" class="ai__model"><CopyText :text="model.id" /></li></ul>
          </section>
        </div>
      </template>
    </div>
    <template v-else-if="kind === 'concurrency'">
      <UNotice tone="info">{{ t('console.account.concurrencyFacts') }}</UNotice><p v-if="concurrency">{{ formatDate(concurrency.observedAt) }}</p>
      <UTable :columns="columns" :rows="(concurrency?.entries ?? []).map(item => ({ ...item, id: item.leaseId }))" :loading="loading"><template #cell-startedAt="{ row }"><span class="mono">{{ formatDate(row.startedAt) }}</span></template></UTable>
      <UPagination :page="concurrency?.page ?? 1" :page-size="20" :sizes="[20]" :total="concurrency?.total ?? 0" :disabled="pending" @update:page="page = $event" /><UButton :disabled="pending" @click="readConcurrency">{{ t(concurrencyError ? 'console.retry' : 'console.refresh') }}</UButton>
    </template>
    <template #footer><UButton :disabled="busy" @click="emit('close')">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>
<style scoped>
.ai__catalog { display: grid; gap: var(--space-3); }
.ai__bar { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-2); }
.ai__search { flex: 1; min-width: 180px; max-width: 280px; margin-right: auto; }
/* 分组区域单独滚动，弹窗标题与工具栏保持可见 */
.ai__groups { display: grid; gap: var(--space-4); max-height: min(460px, 56vh); overflow: auto; }
.ai__group { display: grid; gap: var(--space-2); }
.ai__group h5 { margin: 0; font-size: var(--text-xs); font-weight: 650; color: var(--text-2); }
.ai__grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 6px; margin: 0; padding: 0; list-style: none; }
/* 无边框浅底块；长 ID 换行而不截断 */
.ai__model { display: flex; align-items: center; gap: var(--space-2); min-width: 0; min-height: 36px; padding: 6px var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); font-size: var(--text-sm); transition: background var(--dur-fast) var(--ease); }
.ai__model:hover { background: var(--surface-hover); }
.ai__model :deep(.ct__text) { white-space: normal; overflow-wrap: anywhere; }
</style>
