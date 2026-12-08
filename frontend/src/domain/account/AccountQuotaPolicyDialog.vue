<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UInput, UNotice, UToggleRow } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, getAccountDetail } from '@/api/modules/accounts'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { formatDate, t } from '@/i18n'
import { quotaWindowLabel } from './quotaWindowLabel'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const baseline = ref<Account | null>(null), latest = ref<Account | null>(null), limits = ref<Record<string, string>>({})
const autoCredits = ref(false), loading = ref(false), busy = ref(false), error = ref(''), reconcile = ref(false)
let controller = new AbortController()
function fill(account: Account) { baseline.value = account; limits.value = Object.fromEntries(Object.entries(account.quotaLimits).map(([key, value]) => [key, String(value)])); autoCredits.value = account.autoUseQuotaCredits }
watch(() => props.account, value => { controller.abort(); controller = new AbortController(); baseline.value = null; latest.value = null; error.value = ''; busy.value = false; loading.value = false; reconcile.value = false; if (value) void load(false) })
onScopeDispose(() => controller.abort())
const rows = computed(() => {
  const labels = new Map((baseline.value?.quota.windows ?? []).filter(window => window.accountWide).map(window => [window.key, quotaWindowLabel(window)]))
  for (const key of Object.keys(limits.value)) if (!labels.has(key)) labels.set(key, key)
  return [...labels].map(([key, label]) => ({ key, label }))
})
async function load(check: boolean) {
  if (!props.account || loading.value) return
  const signal = controller.signal; loading.value = true
  try { const result = await getAccountDetail({ accountId: props.account.id }, { signal, silent: true }); if (!signal.aborted) { if (check) latest.value = result.account; else fill(result.account) } }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
function accept(keep: boolean) {
  if (!latest.value) return
  if (keep) baseline.value = latest.value
  else fill(latest.value)
  latest.value = null; reconcile.value = false; error.value = ''
}
async function save() {
  if (!baseline.value || busy.value || reconcile.value) return
  if (Object.values(limits.value).some(value => value !== '' && !/^(?:[1-9]\d?|100)$/.test(value))) { error.value = t('console.account.policyInvalid'); return }
  const signal = controller.signal, account = baseline.value; busy.value = true; error.value = ''
  try {
    await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt },
      ...(account.capabilities.quotaLimitsSupported ? { quotaLimits: Object.fromEntries(Object.entries(limits.value).filter(([, value]) => value !== '').map(([key, value]) => [key, Number(value)])) } : {}),
      ...(account.capabilities.quotaCredits ? { autoUseQuotaCredits: autoCredits.value } : {}),
    }, { signal, silent: true })
    if (!signal.aborted) { emit('saved'); emit('close') }
  } catch (cause) {
    if (!signal.aborted) {
      error.value = operationError(cause)
      reconcile.value = !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status))
    }
  } finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.policy')" size="md" @close="!busy && emit('close')">
    <UNotice tone="info">{{ t('console.account.policyHint') }}</UNotice><UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!baseline || reconcile" :loading="loading" @click="load(reconcile)">{{ t('console.group.checkLatest') }}</UButton>
    <div v-if="latest"><p>{{ formatDate(latest.updatedAt) }}</p><pre>{{ JSON.stringify({ quotaLimits: latest.quotaLimits, autoUseQuotaCredits: latest.autoUseQuotaCredits }, null, 2) }}</pre><UButton @click="accept(false)">{{ t('console.group.useLatest') }}</UButton><UButton @click="accept(true)">{{ t('console.group.keepDraft') }}</UButton></div>
    <fieldset :disabled="busy || loading">
      <UFormGrid v-if="baseline?.capabilities.quotaLimitsSupported" class="aq__grid">
        <UField v-for="row in rows" :key="row.key" :label="row.label + t('console.account.v63fa2ab918')" :hint="t('console.account.v7119ef5c6d')">
          <UInput :model-value="limits[row.key] ?? ''" type="number" unit="%" unlimited-hint :aria-label="row.label" mono @update:model-value="value => limits[row.key] = value" />
        </UField>
      </UFormGrid>
      <div v-if="baseline?.capabilities.quotaCredits" class="aq__toggles"><UToggleRow v-model="autoCredits" :label="t('console.account.v804df535b3')" :description="t('console.account.va1a69bbd8b')" /></div>
    </fieldset>
    <template #footer><UButton :disabled="busy" @click="emit('close')">{{ t('console.close') }}</UButton><UButton variant="primary" :disabled="loading || !baseline || reconcile" :loading="busy" @click="save">{{ t('console.save') }}</UButton></template>
  </UDialog>
</template>
<style scoped>fieldset { border: 0; padding: 0; margin: 0; }.aq__grid { margin-top: var(--space-3); }.aq__toggles { margin-top: var(--space-3); }</style>
