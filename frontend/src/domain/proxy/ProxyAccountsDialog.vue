<script setup lang="ts">
import { computed, ref, watch } from 'vue'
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
watch([search, pageSize], () => { page.value = 1 }, { flush: 'sync' })
const { data, error, loading, refresh } = useRemoteData(signal => getProxyAccounts({
  proxyId: props.proxy.id, page: page.value, pageSize: pageSize.value, search: search.value.trim() || undefined,
}, { signal, silent: true }))
watch(data, value => {
  if (value && page.value > Math.max(1, value.page.totalPages)) page.value = Math.max(1, value.page.totalPages)
})
const columns = computed(() => [
  { key: 'name', label: t('common.fields.name') }, { key: 'provider', label: t('common.providers.filter') },
  { key: 'actions', label: t('console.actions'), kind: 'actions' as const },
])
const pending = ref<OutboundProxyAccount | null>(null)
const saving = ref(false)
const saveError = ref('')
async function unlink() {
  if (!pending.value || saving.value) return
  saving.value = true; saveError.value = ''
  try {
    await removeProxyAccount({ proxyId: props.proxy.id, accountId: pending.value.id }, { silent: true })
    pending.value = null
    refresh()
    emit('changed')
  }
  catch (cause) { saveError.value = operationError(cause) }
  finally { saving.value = false }
}
</script>
<template>
  <UDialog :open="true" :title="t('console.proxy.linkedAccounts') + ' · ' + proxy.name" size="lg" @close="!saving && emit('close')">
    <UInput v-model="search" :aria-label="t('console.search')" :placeholder="t('console.search')" clearable />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <UTable :rows="data?.items ?? []" :columns="columns" :loading="loading" :interactive="false">
      <template #cell-name="{ row }">{{ accountLabel(row) }}</template>
      <template #cell-actions="{ row }"><UButton size="sm" :disabled="saving" @click="pending = row; saveError = ''">{{ t('console.proxy.unlink') }}</UButton></template>
      <template #empty>{{ t('console.none') }}</template>
    </UTable>
    <UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.page.total ?? 0" :disabled="loading" />
    <UNotice v-if="pending" tone="warn">{{ t('console.proxy.unlinkConfirm', { name: accountLabel(pending) }) }}</UNotice>
    <UNotice v-if="saveError" tone="danger">{{ saveError }}</UNotice>
    <template #footer><UButton :disabled="saving" @click="pending ? pending = null : emit('close')">{{ t('console.cancel') }}</UButton><UButton v-if="pending" variant="danger" :loading="saving" @click="unlink">{{ t('console.confirm') }}</UButton></template>
  </UDialog>
</template>
