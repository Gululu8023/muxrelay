<script setup lang="ts">
import { ref, watch, onScopeDispose } from 'vue'
import { UButton, UNotice, UToggleRow } from '@/ui'
import { getAccountResetCreditAutomation, setAccountResetCreditAutomation } from '@/api/modules/accounts'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, t } from '@/i18n'
const props = defineProps<{ accountId: string }>()
const enabled = ref(false), busy = ref(false), actionError = ref('')
let controller = new AbortController()
watch(() => props.accountId, () => { controller.abort(); controller = new AbortController(); busy.value = false; actionError.value = '' })
onScopeDispose(() => controller.abort())
const { data, loading, error, refresh } = useRemoteData(signal => getAccountResetCreditAutomation({ accountId: props.accountId }, { signal, silent: true }))
watch(data, value => { if (value) enabled.value = value.enabled })
async function save() {
  if (busy.value || !data.value) return
  const signal = controller.signal; busy.value = true; actionError.value = ''
  try { const result = await setAccountResetCreditAutomation({ accountId: props.accountId, enabled: enabled.value }, { signal, silent: true }); if (!signal.aborted) { enabled.value = result.enabled; refresh() } }
  catch (cause) { if (!signal.aborted) actionError.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <div class="aq__toggles">
    <UNotice v-if="error || actionError" tone="danger">{{ error || actionError }} <UButton v-if="error" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <UToggleRow v-model="enabled" :disabled="busy || loading || !data" :label="t('console.account.creditAutomation')" :description="t('console.account.v4d36d4bcaa')" @update:model-value="save" />
    <p class="faint aq__hint">{{ t('console.account.va221340eab') }}</p>
    <p v-if="data?.nextDiscoveryAt" class="faint aq__hint">{{ t('console.account.nextDiscovery') }} · {{ formatDate(data.nextDiscoveryAt) }}</p>
    <p v-if="data?.nextConsumeAt" class="faint aq__hint">{{ t('console.account.nextConsume') }} · {{ formatDate(data.nextConsumeAt) }}</p>
    <p v-if="data?.lastResult" class="faint aq__hint">{{ t('console.account.creditResult', { code: data.lastResult }) }}</p>
    <UButton v-if="data && enabled !== data.enabled" size="sm" :loading="busy" @click="save">{{ t('console.save') }}</UButton>
  </div>
</template>
<style scoped>.aq__toggles { margin-top: var(--space-3); }.aq__hint { margin-top: var(--space-2); font-size: var(--fs-hint); }</style>
