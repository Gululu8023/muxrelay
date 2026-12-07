<script lang="ts">
// 弹窗重开仍保留未知兑换标识；标识不含凭据，同一回执不能被当作另一笔兑换重放。
const pendingRedemptions = new Map<string, { id: string, creditId: string }>()
</script>
<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { UButton, UDialog, UNotice, UToggleRow, UValue } from '@/ui'
import DetailList from '@/patterns/DetailList.vue'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, getAccountDetail, getAccountQuotaForecast, getAccountResetCredits, consumeAccountResetCredit } from '@/api/modules/accounts'
import { resolveAccountResetCredit } from '@/api/modules/accounts/reset-credits'
import type { AccountResetCredit } from '@/api/modules/accounts/reset-credits'
import AccountResetAutomation from './AccountResetAutomation.vue'
import { useRemoteData } from '@/composables/useRemoteData'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'
const props = defineProps<{ account: Account | null, kind: 'forecast' | 'credits' }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const busy = ref(false), error = ref(''), creditId = ref(''), redeemId = ref(''), resultCode = ref('')
const resolving = ref(false)
const autoCredits = ref(false), baseline = ref<Account | null>(null), latest = ref<Account | null>(null), reconcile = ref(false)
let controller = new AbortController()
watch([() => props.account, () => props.kind], () => {
  controller.abort(); controller = new AbortController(); busy.value = false; error.value = ''; resultCode.value = ''; baseline.value = props.account; autoCredits.value = props.account?.autoUseQuotaCredits ?? false; latest.value = null; reconcile.value = false
  const pending = props.account && pendingRedemptions.get(props.account.id)
  redeemId.value = pending?.id ?? ''; creditId.value = pending?.creditId ?? ''
  resolving.value = false
}, { immediate: true })
onScopeDispose(() => controller.abort())
const { data: forecast, loading: forecastLoading, error: forecastError } = useRemoteData(signal => props.account && props.kind === 'forecast' ? getAccountQuotaForecast({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
const { data: credits, loading: creditsLoading, error: creditError, refresh: readCredits } = useRemoteData(signal => props.account && props.kind === 'credits' ? getAccountResetCredits({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
const inventory = computed(() => credits.value?.credits ?? [])
const selectedCredit = computed(() => inventory.value.find(credit => credit.id === creditId.value))
const pending = computed(() => credits.value?.pendingRedemption)
function canUse(credit: AccountResetCredit) {
  return credit.status === 'available' && (!credit.expiresAt || Date.parse(credit.expiresAt) > Date.now())
    && (credit.remaining == null ? credit.usableNow !== false : credit.usableNow === true)
}
const canConfirm = computed(() => !pending.value && !creditsLoading.value && !creditError.value
  && !!creditId.value && (!!redeemId.value || creditId.value === 'auto' || !!selectedCredit.value && canUse(selectedCredit.value)))
function creditStatus(credit: AccountResetCredit) {
  if (credit.status === 'available' && credit.remaining != null && credit.usableNow !== true)
    return t(credit.usableNow === false ? 'console.account.creditNotUsable' : 'console.account.creditUsabilityUnknown')
  const states = ['available', 'expired', 'depleted', 'scheduled', 'paused']
  return credit.status && states.includes(credit.status) ? t('console.account.creditStates.' + credit.status) : credit.status
}
const balance = computed(() => baseline.value?.quota.credits?.unlimited ? t('console.unlimited') : baseline.value?.quota.credits?.balance ?? null)
async function consume() {
  if (!props.account || busy.value || !canConfirm.value) return
  busy.value = true; error.value = ''
  const signal = controller.signal, accountId = props.account.id
  try {
    redeemId.value ||= crypto.randomUUID()
    pendingRedemptions.set(accountId, { id: redeemId.value, creditId: creditId.value })
    const result = await consumeAccountResetCredit({ accountId, creditId: creditId.value === 'auto' ? undefined : creditId.value, redeemRequestId: redeemId.value }, { signal, silent: true })
    if (signal.aborted) return
    pendingRedemptions.delete(accountId); creditId.value = ''; redeemId.value = ''; resultCode.value = result.code; readCredits(); emit('changed')
  } catch (cause) {
    if (!signal.aborted) {
      error.value = operationError(cause)
      if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408 && cause.code !== 50202) { pendingRedemptions.delete(accountId); redeemId.value = '' }
      readCredits()
    }
  } finally { if (!signal.aborted) busy.value = false }
}
async function resolveRedemption() {
  if (!props.account || !pending.value || busy.value || !resolving.value) return
  const signal = controller.signal, accountId = props.account.id, requestId = pending.value.requestId
  busy.value = true; error.value = ''
  try {
    await resolveAccountResetCredit({ accountId, redeemRequestId: requestId, confirm: 'verified_upstream' }, { signal, silent: true })
    if (!signal.aborted) { pendingRedemptions.delete(accountId); creditId.value = ''; redeemId.value = ''; resolving.value = false; readCredits(); emit('changed') }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
async function saveCredits() {
  if (!baseline.value || busy.value || reconcile.value) return
  const signal = controller.signal, account = baseline.value; busy.value = true; error.value = ''
  try {
    await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt }, autoUseQuotaCredits: autoCredits.value }, { signal, silent: true })
    const current = await getAccountDetail({ accountId: account.id }, { signal, silent: true })
    if (!signal.aborted) { baseline.value = current.account; emit('changed') }
  } catch (cause) { if (!signal.aborted) { error.value = operationError(cause); reconcile.value = true } }
  finally { if (!signal.aborted) busy.value = false }
}
async function check() {
  if (!props.account || busy.value) return
  const signal = controller.signal; busy.value = true
  try { const current = await getAccountDetail({ accountId: props.account.id }, { signal, silent: true }); if (!signal.aborted) latest.value = current.account }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
function accept(keep: boolean) { if (!latest.value) return; baseline.value = latest.value; if (!keep) autoCredits.value = latest.value.autoUseQuotaCredits; latest.value = null; reconcile.value = false; error.value = '' }
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.' + kind) + ' · ' + (account?.name ?? '')" size="md" @close="!busy && emit('close')">
    <UNotice v-if="error || forecastError || creditError" tone="danger">{{ error || forecastError || creditError }}</UNotice>
    <p v-if="forecastLoading || creditsLoading">{{ t('console.loading') }}</p>
    <template v-if="kind === 'credits' && account">
      <DetailList :items="[{ label: t('console.account.v6c543f0f97'), key: 'balance' }, { label: t('console.account.v5097ca17a9'), key: 'cards' }]"><template #default="{ item }"><UValue :value="item.key === 'balance' ? balance : credits?.availableCount" /></template></DetailList>
      <p v-if="resultCode">{{ t('console.account.creditResult', { code: resultCode }) }}</p>
      <div v-if="account.capabilities.quotaCredits" class="aq__toggles"><UToggleRow v-model="autoCredits" :disabled="busy || reconcile" :label="t('console.account.v804df535b3')" :description="t('console.account.va1a69bbd8b')" @update:model-value="saveCredits" /></div>
      <UButton v-if="reconcile" :loading="busy" @click="check">{{ t('console.group.checkLatest') }}</UButton>
      <UNotice v-if="latest" tone="warn">{{ t('console.account.autoCredits') }}: {{ t(latest.autoUseQuotaCredits ? 'console.enabled' : 'console.disabled') }}<UButton @click="accept(false)">{{ t('console.group.useLatest') }}</UButton><UButton @click="accept(true)">{{ t('console.group.keepDraft') }}</UButton></UNotice>
      <AccountResetAutomation v-if="account.capabilities.resetCreditAutomation" :account-id="account.id" />
      <UNotice v-if="pending" tone="warn" class="aq__toggles" :title="t('console.account.creditPending')">
        <p>{{ t('console.account.creditPendingHint') }}</p>
        <p class="faint">{{ pending.creditId }} · {{ pending.requestId }}</p>
        <UButton v-if="!resolving" size="sm" :disabled="busy" @click="resolving = true">{{ t('console.account.creditVerified') }}</UButton>
        <template v-else><p>{{ t('console.account.creditResolveHint') }}</p><UButton size="sm" variant="danger" :loading="busy" @click="resolveRedemption">{{ t('console.account.creditResolve') }}</UButton></template>
      </UNotice>
      <template v-if="account.capabilities.consumeResetCredit">
        <template v-if="!creditId || pending">
          <div v-for="credit in inventory" :key="credit.id" class="aq__card"><div><b>{{ credit.title || credit.id }}</b><p class="faint">{{ formatDate(credit.expiresAt) }} · {{ credit.clears.length ? credit.clears.join(', ') : credit.resetType ?? '—' }}</p><p class="faint">{{ creditStatus(credit) }}<template v-if="credit.remaining != null"> · {{ t('console.account.creditRemaining', { count: credit.remaining }) }}</template></p></div><UButton size="sm" :disabled="busy || !!pending || creditsLoading || !!creditError || !canUse(credit)" @click="creditId = credit.id">{{ t('console.account.ve9424b9cfe') }}</UButton></div>
          <div v-if="credits?.availableCount && !credits.credits.length" class="aq__card"><b>{{ t('console.account.v5097ca17a9') }}</b><UButton size="sm" :disabled="busy || !!pending" @click="creditId = 'auto'">{{ t('console.account.ve9424b9cfe') }}</UButton></div>
        </template>
        <UNotice v-else tone="warn" :title="t('console.account.va264e840d4')"><p>{{ selectedCredit?.title || creditId }}</p><p v-if="selectedCredit" class="faint">{{ selectedCredit.resetType ?? '—' }} · {{ formatDate(selectedCredit.expiresAt) }}</p>{{ t(selectedCredit?.remaining != null ? 'console.account.claudeCreditsHint' : 'console.account.creditsHint') }}<UButton v-if="!redeemId" size="sm" variant="ghost" :disabled="busy" @click="creditId = ''">{{ t('console.close') }}</UButton></UNotice>
      </template>
      <UNotice v-else tone="info" class="aq__toggles">{{ t('console.account.v079638758a') }}</UNotice>
      <UButton size="sm" variant="ghost" :disabled="busy" @click="readCredits">{{ t('console.refresh') }}</UButton>
    </template>
    <template v-else-if="kind === 'forecast'">
      <template v-for="item in forecast?.forecasts ?? []" :key="item.period">
        <UNotice v-if="item.unavailableReason" tone="info">{{ t('console.account.' + item.period) }} · {{ t('console.account.forecastReason.' + item.unavailableReason) }}</UNotice>
        <DetailList v-else :items="[{ label: t('console.account.ve9bf2c2fea'), key: 'period' }, { label: t('common.v937683da32'), key: 'used' }, { label: t('console.account.v31cd9d92a1'), key: 'tokens' }, { label: t('console.account.v69798fa8e7'), key: 'cost' }]"><template #default="{ item: row }"><template v-if="row.key === 'period'">{{ t('console.account.' + item.period) }}</template><UValue v-else-if="row.key === 'used'" :value="item.source?.usedPercent == null ? null : formatNumber(item.source.usedPercent) + '%'" /><UValue v-else-if="row.key === 'tokens'" :value="item.estimatedTokens == null ? null : formatNumber(item.estimatedTokens) + ' Token'" /><UValue v-else :value="item.estimatedUsd == null ? null : formatUsd(String(item.estimatedUsd))" /></template></DetailList>
        <p v-if="item.source" class="faint aq__hint">{{ item.source.label }} · {{ formatDate(item.source.observedAt) }} · {{ formatDate(item.source.resetAt) }}</p>
        <UNotice v-if="item.lowSample || item.incompleteCost || item.incompleteTokens" tone="warn">{{ t('console.account.forecastIncomplete') }}</UNotice>
      </template>
      <p class="faint aq__hint">{{ t('console.account.forecastHint') }}</p>
    </template>
    <template #footer><UButton :disabled="busy" @click="emit('close')">{{ t('console.close') }}</UButton><UButton v-if="kind === 'credits' && baseline?.capabilities.quotaCredits && autoCredits !== baseline.autoUseQuotaCredits" variant="primary" :disabled="reconcile" :loading="busy" @click="saveCredits">{{ t('console.save') }}</UButton><UButton v-if="kind === 'credits' && creditId && !pending" variant="danger" :disabled="!canConfirm" :loading="busy" @click="consume">{{ t('console.account.v96f2cb4f04') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
.aq__grid { margin-top: var(--space-3); }
.aq__toggles { margin-top: var(--space-3); }
.aq__hint { margin-top: var(--space-2); font-size: var(--fs-hint); }
.aq__card { display: flex; align-items: center; justify-content: space-between; gap: var(--space-3); margin-top: var(--space-3); padding: var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); }
.aq__card p { font-size: var(--text-xs); margin-top: 2px; }
</style>
