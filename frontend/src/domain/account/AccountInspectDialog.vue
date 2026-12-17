<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { UButton, UDialog, UNotice, UPagination, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { getAccountModels, refreshAccountModels, getAccountModelCatalog, getAccountConcurrency } from '@/api/modules/accounts'
import AccountProfileDialog from './AccountProfileDialog.vue'
import AccountQuotaDialog from './AccountQuotaDialog.vue'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, t } from '@/i18n'
const props = defineProps<{ account: Account | null, kind: 'models' | 'profile' | 'forecast' | 'credits' | 'concurrency' }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const page = ref(1), busy = ref(false), error = ref('')
let controller = new AbortController()
watch([() => props.account, () => props.kind], () => { controller.abort(); controller = new AbortController(); page.value = 1; busy.value = false; error.value = '' })
onScopeDispose(() => controller.abort())
const { data: models, error: modelError, refresh: readModels } = useRemoteData(signal => props.account && props.kind === 'models' ? getAccountModels({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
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
    if (kind === 'refreshModels') { await refreshAccountModels({ accountId }, { signal, silent: true }); if (!signal.aborted) readModels() }
    else {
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
  <AccountQuotaDialog v-else-if="kind === 'forecast' || kind === 'credits'" :account="account" :kind="kind" @close="emit('close')" @changed="emit('changed')" />
  <UDialog v-else :open="!!account" :title="t(kind === 'concurrency' ? 'console.account.liveRequests' : 'console.account.' + kind)" size="lg" :stable="kind === 'concurrency'" @close="!busy && emit('close')">
    <UNotice v-if="error || modelError || concurrencyError" tone="danger">{{ error || modelError || concurrencyError }}</UNotice>
    <template v-if="kind === 'models'">
      <div class="ai__actions"><UButton :loading="busy" @click="action('refreshModels')">{{ t('console.refresh') }}</UButton><UButton v-if="account?.provider === 'openai' && account.authenticationKind === 'oauth'" :disabled="busy" @click="action('catalog')">{{ t('console.account.downloadCatalog') }}</UButton></div>
      <p v-if="models?.observedAt">{{ formatDate(models.observedAt) }}</p><div class="ai__models"><div v-for="model in models?.models ?? []" :key="model.id"><b>{{ model.id }}</b><span>{{ model.label }}</span></div></div>
    </template>
    <template v-else-if="kind === 'concurrency'">
      <UNotice tone="info">{{ t('console.account.concurrencyFacts') }}</UNotice><p v-if="concurrency">{{ formatDate(concurrency.observedAt) }}</p>
      <UTable :columns="columns" :rows="(concurrency?.entries ?? []).map(item => ({ ...item, id: item.leaseId }))" :loading="loading"><template #cell-startedAt="{ row }"><span class="mono">{{ formatDate(row.startedAt) }}</span></template></UTable>
      <UPagination :page="concurrency?.page ?? 1" :page-size="20" :sizes="[20]" :total="concurrency?.total ?? 0" :disabled="pending" @update:page="page = $event" /><UButton :disabled="pending" @click="readConcurrency">{{ t(concurrencyError ? 'console.retry' : 'console.refresh') }}</UButton>
    </template>
    <template #footer><UButton :disabled="busy" @click="emit('close')">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>
<style scoped>.ai__actions { display: flex; gap: 8px; }.ai__models { display: grid; gap: 12px; max-height: 440px; overflow: auto; }.ai__models > div { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; align-items: center; }</style>
