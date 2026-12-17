<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { UButton, UDialog, UInput, UNotice, UPagination, UTable } from '@/ui'
import { getProxyAccounts, removeProxyAccount } from '@/api/modules/proxies'
import type { OutboundProxyAccount, OutboundProxyRecord } from '@/api/modules/proxies'
import { accountLabel } from '@/domain/account/accountLabel'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = defineProps<{ proxy: OutboundProxyRecord }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const page = ref(1)
const pageSize = ref(10)
const search = ref('')
watch([() => props.proxy.id, search, pageSize], () => { page.value = 1 }, { flush: 'sync' })
const { data, error, loading, pending: fetching, refresh } = useRemoteData(async signal => {
  const result = await getProxyAccounts({
    proxyId: props.proxy.id, page: page.value, pageSize: pageSize.value, search: search.value.trim() || undefined,
  }, { signal, silent: true })
  // 解除末页最后一个关联后，直接请求新的末页，保留旧表直到有效页返回。
  const last = Math.max(1, result.page.totalPages)
  if (!signal.aborted && result.page.page > last) page.value = last
  return result
}, { key: () => props.proxy.id })
const columns = computed(() => [
  { key: 'name', label: t('common.fields.name') }, { key: 'provider', label: t('common.providers.filter') },
  { key: 'actions', label: t('console.actions'), kind: 'actions' as const },
])
const pending = ref<OutboundProxyAccount | null>(null)
const saving = ref(false)
const saveError = ref('')
const disabled = computed(() => saving.value || fetching.value || !!error.value)
// 查询期间和失败后仍能看见旧页，但解除关联的确认不能跨代理、搜索条件或页码。
watch([() => props.proxy.id, search, pageSize, page], () => {
  pending.value = null; saveError.value = ''
}, { flush: 'sync' })
let controller = new AbortController()
watch(() => props.proxy.id, () => {
  controller.abort(); controller = new AbortController(); saving.value = false
})
onScopeDispose(() => controller.abort())
async function unlink() {
  if (!pending.value || disabled.value) return
  const signal = controller.signal
  saving.value = true; saveError.value = ''
  try {
    await removeProxyAccount({ proxyId: props.proxy.id, accountId: pending.value.id }, { signal, silent: true })
    if (signal.aborted) return
    pending.value = null
    refresh()
    emit('changed')
  }
  catch (cause) { if (!signal.aborted) saveError.value = operationError(cause) }
  finally { if (!signal.aborted) saving.value = false }
}
</script>
<template>
  <UDialog :open="true" :title="t('console.proxy.linkedAccounts') + ' · ' + proxy.name" size="lg" stable @close="!saving && emit('close')">
    <UInput v-model="search" :aria-label="t('console.search')" :placeholder="t('console.search')" :clearable="!saving" :disabled="saving" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <UTable :rows="data?.items ?? []" :columns="columns" :loading="loading" :interactive="false">
      <template #cell-name="{ row }">{{ accountLabel(row) }}</template>
      <template #cell-actions="{ row }"><UButton size="sm" :disabled="disabled" @click="pending = row; saveError = ''">{{ t('console.proxy.unlink') }}</UButton></template>
      <template #empty>{{ t('console.none') }}</template>
    </UTable>
    <UPagination :page="data?.page.page ?? 1" :page-size="data?.page.pageSize ?? pageSize" :total="data?.page.total ?? 0" :disabled="disabled" @update:page="page = $event" @update:page-size="pageSize = $event" />
    <UNotice v-if="pending" tone="warn">{{ t('console.proxy.unlinkConfirm', { name: accountLabel(pending) }) }}</UNotice>
    <UNotice v-if="saveError" tone="danger">{{ saveError }}</UNotice>
    <template #footer><UButton :disabled="saving" @click="pending ? pending = null : emit('close')">{{ t('console.cancel') }}</UButton><UButton v-if="pending" variant="danger" :disabled="disabled" :loading="saving" @click="unlink">{{ t('console.confirm') }}</UButton></template>
  </UDialog>
</template>
