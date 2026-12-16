<script lang="ts">
// 弹窗重开仍保留未知兑换标识；标识不含凭据，同一回执不能被当作另一笔兑换重放。
type Redemption = { id: string, creditId: string | null }
const pendingRedemptions = new Map<string, Redemption>()

function newRedemptionId() {
  if (crypto.randomUUID) return crypto.randomUUID()
  // 局域网 HTTP 下没有 randomUUID，仍用安全随机字节，按 UUIDv4 设置版本和变体位。
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  bytes[6] = (bytes[6]! & 0x0f) | 0x40
  bytes[8] = (bytes[8]! & 0x3f) | 0x80
  const hex = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('')
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join('-')
}
</script>
<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { UButton, UDialog, UNotice, UToggleRow, UValue } from '@/ui'
import DetailList from '@/patterns/DetailList.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, getAccountDetail, getAccountQuotaForecast, getAccountResetCredits, consumeAccountResetCredit } from '@/api/modules/accounts'
import { getPendingAccountResetCredit, resolveAccountResetCredit } from '@/api/modules/accounts/reset-credits'
import type { AccountResetCredit } from '@/api/modules/accounts/reset-credits'
import AccountResetAutomation from './AccountResetAutomation.vue'
import { accountLabel } from './accountLabel'
import { useRemoteData } from '@/composables/useRemoteData'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, formatUsd, t } from '@/i18n'
const props = defineProps<{ account: Account | null, kind: 'forecast' | 'credits' }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const busy = ref(false), error = ref(''), resultCode = ref('')
// undefined 表示未选卡，null 表示由上游选卡，不能占用真实卡号（例如 "auto"）。
const creditId = ref<string | null>()
const previous = ref<Redemption>(), verifiedRequestId = ref('')
const autoCredits = ref(false), baseline = ref<Account | null>(null), latest = ref<Account | null>(null)
const reconcile = ref<'conflict' | 'unknown' | 'saved' | null>(null), readError = ref('')
const decision = computed(() => busy.value || readError.value ? null : latest.value)
const reconcileNotice = computed(() => {
  if (reconcile.value === 'saved') return readError.value ? t('console.account.autoCreditsSaved') : undefined
  return t(reconcile.value === 'unknown' ? 'console.unknownResult' : 'console.conflict')
})
let controller = new AbortController()
watch([() => props.account, () => props.kind], () => {
  controller.abort(); controller = new AbortController(); busy.value = false; error.value = ''; resultCode.value = ''; baseline.value = props.account; autoCredits.value = props.account?.autoUseQuotaCredits ?? false; latest.value = null; reconcile.value = null; readError.value = ''
  previous.value = props.account ? pendingRedemptions.get(props.account.id) : undefined
  creditId.value = previous.value?.creditId
  verifiedRequestId.value = ''
}, { immediate: true })
onScopeDispose(() => controller.abort())
const { data: forecast, loading: forecastLoading, error: forecastError } = useRemoteData(signal => props.account && props.kind === 'forecast' ? getAccountQuotaForecast({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
const { data: snapshot, pending: readingCredits, error: creditError, refresh: readCredits } = useRemoteData(async signal => {
  const account = props.account
  if (!account || props.kind !== 'credits') return null
  const params = { accountId: account.id }, options = { signal, silent: true }
  try {
    const credits = await getAccountResetCredits(params, options)
    return { credits, pending: credits.pendingRedemption, inventoryError: '' }
  } catch (cause) {
    if (signal.aborted) throw cause
    // 库存不可读时只查本地未决记录，供人工核对；不能据此推断库存或发起兑换。
    const { pendingRedemption } = await getPendingAccountResetCredit(params, options)
    return { credits: null, pending: pendingRedemption, inventoryError: operationError(cause) }
  }
})
// 同账号刷新会保留旧快照；刷新中和失败时都不能恢复旧库存或旧的核对目标。
const current = computed(() => readingCredits.value || creditError.value ? null : snapshot.value)
const message = computed(() => error.value || forecastError.value || creditError.value || current.value?.inventoryError)
const credits = computed(() => current.value?.credits)
const pending = computed(() => current.value?.pending)
const inventory = computed(() => credits.value?.credits ?? [])
const creditFields = computed(() => [
  ...(props.account?.capabilities.quotaCredits ? [{ label: t('console.account.v6c543f0f97'), key: 'balance' }] : []),
  { label: t(inventory.value.some(credit => credit.remaining != null) ? 'console.account.creditCount' : 'console.account.v5097ca17a9'), key: 'cards' },
])
const selectedCredit = computed(() => inventory.value.find(credit => credit.id === creditId.value))
const autoSelect = computed(() => !!credits.value?.availableCount && !inventory.value.length)
function canUse(credit: AccountResetCredit) {
  return credit.canConsume && (!credit.expiresAt || Date.parse(credit.expiresAt) > Date.now())
}
// 刷新保留选卡，按最新库存判断能否确认；人工核对只对当次读取的未决记录有效。
watch(current, () => { verifiedRequestId.value = '' })
const confirming = computed(() => !!props.account?.capabilities.consumeResetCredit && !!credits.value && !pending.value && creditId.value !== undefined)
const canConfirm = computed(() => confirming.value
  && (previous.value ? creditId.value === previous.value.creditId
    : creditId.value === null ? autoSelect.value : !!selectedCredit.value && canUse(selectedCredit.value)))
function creditStatus(credit: AccountResetCredit) {
  if (credit.status === 'available' && !canUse(credit)) {
    if (credit.expiresAt && Date.parse(credit.expiresAt) <= Date.now()) return t('console.account.creditStates.expired')
    return t(credit.usableNow == null ? 'console.account.creditUsabilityUnknown' : 'console.account.creditNotUsable')
  }
  const states = ['available', 'expired', 'depleted', 'scheduled', 'paused', 'ineligible', 'eligibility_unknown']
  return credit.status && states.includes(credit.status) ? t('console.account.creditStates.' + credit.status) : credit.status
}
const balance = computed(() => baseline.value?.quota.credits?.unlimited ? t('console.unlimited') : baseline.value?.quota.credits?.balance ?? null)
async function consume() {
  if (!props.account || busy.value || creditId.value === undefined || !canConfirm.value) return
  // 确认期间可能已过期，Date.now() 的变化不会使计算属性重新求值。
  if (!previous.value && selectedCredit.value && !canUse(selectedCredit.value)) {
    creditId.value = undefined
    return
  }
  busy.value = true; error.value = ''; resultCode.value = ''
  const signal = controller.signal, accountId = props.account.id
  try {
    const request = previous.value ?? { id: newRedemptionId(), creditId: creditId.value }
    pendingRedemptions.set(accountId, request)
    const result = await consumeAccountResetCredit({ accountId, creditId: request.creditId ?? undefined, redeemRequestId: request.id }, { signal, silent: true })
    if (signal.aborted) return
    pendingRedemptions.delete(accountId); creditId.value = undefined; previous.value = undefined; resultCode.value = result.code; readCredits(); emit('changed')
  } catch (cause) {
    if (!signal.aborted) {
      error.value = operationError(cause)
      if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408 && cause.code !== 50202) {
        pendingRedemptions.delete(accountId)
      }
      previous.value = pendingRedemptions.get(accountId)
      readCredits()
    }
  } finally { if (!signal.aborted) busy.value = false }
}
async function resolveRedemption() {
  if (!props.account || !pending.value || busy.value || readingCredits.value || verifiedRequestId.value !== pending.value.requestId) return
  const signal = controller.signal, accountId = props.account.id, requestId = pending.value.requestId
  busy.value = true; error.value = ''; verifiedRequestId.value = ''
  try {
    await resolveAccountResetCredit({ accountId, redeemRequestId: requestId, confirm: 'verified_upstream' }, { signal, silent: true })
    if (!signal.aborted) {
      if (previous.value?.id === requestId) { pendingRedemptions.delete(accountId); previous.value = undefined }
      creditId.value = previous.value?.creditId
      readCredits(); emit('changed')
    }
  } catch (cause) { if (!signal.aborted) { error.value = operationError(cause); readCredits() } }
  finally { if (!signal.aborted) busy.value = false }
}
async function saveCredits() {
  if (!baseline.value || busy.value || reconcile.value) return
  const signal = controller.signal, account = baseline.value; busy.value = true; error.value = ''
  try {
    await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt }, autoUseQuotaCredits: autoCredits.value }, { signal, silent: true })
    if (signal.aborted) return
    reconcile.value = 'saved'
  } catch (cause) {
    if (signal.aborted || (cause instanceof ApiError && cause.kind === 'cancelled')) return
    if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status)) {
      error.value = operationError(cause)
      return
    }
    reconcile.value = cause instanceof ApiError && cause.status === 409 ? 'conflict' : 'unknown'
  } finally { if (!signal.aborted) busy.value = false }
  // 写入成功后，即使详情读取失败也要通知列表刷新，重试只能重新读取。
  const saved = reconcile.value === 'saved'
  await check()
  if (saved && !signal.aborted) emit('changed')
}
async function check() {
  if (!props.account || busy.value || !reconcile.value) return
  const signal = controller.signal; busy.value = true; readError.value = ''; latest.value = null
  try {
    const current = await getAccountDetail({ accountId: props.account.id }, { signal, silent: true })
    if (signal.aborted) return
    if (reconcile.value === 'saved') { baseline.value = current.account; autoCredits.value = current.account.autoUseQuotaCredits; reconcile.value = null }
    else latest.value = current.account
  } catch (cause) { if (!signal.aborted) readError.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
// 仅保存自动使用额度的开关，选卡、兑换和未决记录核销仍须单独确认。
const submitOnKeep = computed(() => !!decision.value?.capabilities.quotaCredits && autoCredits.value !== decision.value.autoUseQuotaCredits)
async function accept(keep: boolean) {
  const current = decision.value
  if (!current) return
  const submit = keep && submitOnKeep.value
  baseline.value = current
  if (!keep) autoCredits.value = current.autoUseQuotaCredits
  latest.value = null; reconcile.value = null
  if (submit) await saveCredits()
}
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.' + kind) + ' · ' + accountLabel(account)" size="md" @close="!busy && emit('close')">
    <UNotice v-if="message" tone="danger">{{ message }}</UNotice>
    <p v-if="forecastLoading || readingCredits">{{ t('console.loading') }}</p>
    <template v-if="kind === 'credits' && account">
      <DetailList :items="creditFields"><template #default="{ item }"><UValue :value="item.key === 'balance' ? balance : !credits && !readingCredits ? t('console.account.creditInventoryUnknown') : credits?.availableCount" /></template></DetailList>
      <p v-if="resultCode">{{ t('console.account.creditResult', { code: resultCode }) }}</p>
      <div v-if="account.capabilities.quotaCredits" class="aq__toggles"><UToggleRow v-model="autoCredits" :disabled="busy || !!reconcile" :label="t('console.account.v804df535b3')" :description="t('console.account.va1a69bbd8b')" @update:model-value="saveCredits" /></div>
      <ReconcilePanel v-if="reconcile" compact :notice="reconcileNotice" :loading="busy" :error="readError" :updated-at="latest?.updatedAt" @retry="check">
        <ConfigComparison v-if="latest" :keep-hint="submitOnKeep" :before="{ autoCredits: latest.autoUseQuotaCredits }" :after="{ autoCredits }" :before-label="t('console.reconcile.latest')" :after-label="t('console.comparison.draft')" :labels="{ autoCredits: t('console.account.autoCredits') }" caption="" />
      </ReconcilePanel>
      <AccountResetAutomation v-if="account.capabilities.resetCreditAutomation" :account-id="account.id" />
      <UNotice v-if="pending" tone="warn" class="aq__toggles" :title="t('console.account.creditPending')">
        <p>{{ t('console.account.creditPendingHint') }}</p>
        <p class="faint">{{ pending.creditId }} · {{ pending.requestId }}</p>
        <UButton v-if="verifiedRequestId !== pending.requestId" size="sm" :disabled="busy || readingCredits" @click="verifiedRequestId = pending.requestId">{{ t('console.account.creditVerified') }}</UButton>
        <template v-else><p>{{ t('console.account.creditResolveHint') }}</p><UButton size="sm" variant="danger" :loading="busy" @click="resolveRedemption">{{ t('console.account.creditResolve') }}</UButton></template>
      </UNotice>
      <template v-if="account.capabilities.consumeResetCredit">
        <template v-if="!confirming">
          <div v-for="credit in inventory" :key="credit.id" class="aq__card"><div><b>{{ credit.title || credit.id }}</b><p class="faint">{{ formatDate(credit.expiresAt) }} · {{ credit.clears.length ? credit.clears.join(', ') : credit.resetType ?? '—' }}</p><p class="faint">{{ creditStatus(credit) }}<template v-if="credit.remaining != null"> · {{ t('console.account.creditRemaining', { count: credit.remaining }) }}</template></p></div><UButton size="sm" :disabled="busy || !!pending || !canUse(credit)" @click="creditId = credit.id">{{ t('console.account.ve9424b9cfe') }}</UButton></div>
          <div v-if="autoSelect" class="aq__card"><b>{{ t('console.account.v5097ca17a9') }}</b><UButton size="sm" :disabled="busy || !!pending" @click="creditId = null">{{ t('console.account.ve9424b9cfe') }}</UButton></div>
        </template>
        <UNotice v-else tone="warn" :title="t('console.account.va264e840d4')"><p>{{ selectedCredit?.title || (creditId ?? 'auto') }}</p><p v-if="selectedCredit" class="faint">{{ selectedCredit.resetType ?? '—' }} · {{ formatDate(selectedCredit.expiresAt) }}</p>{{ t('console.account.creditsHint') }}<UButton v-if="!previous" size="sm" variant="ghost" :disabled="busy" @click="creditId = undefined">{{ t('console.close') }}</UButton></UNotice>
      </template>
      <UNotice v-else tone="info" class="aq__toggles">{{ t('console.account.v079638758a') }}</UNotice>
      <UButton size="sm" variant="ghost" :disabled="busy" @click="readCredits">{{ t('console.refresh') }}</UButton>
    </template>
    <template v-else-if="kind === 'forecast'">
      <template v-for="item in forecast?.forecasts ?? []" :key="item.period">
        <UNotice v-if="item.unavailableReason" tone="info">{{ t('console.account.' + item.period) }} · {{ t('console.account.forecastReason.' + item.unavailableReason) }}</UNotice>
        <DetailList v-else :items="[{ label: t('console.account.ve9bf2c2fea'), key: 'period' }, { label: t('common.v937683da32'), key: 'used' }, { label: t('console.account.v31cd9d92a1'), key: 'tokens' }, { label: t('console.account.v69798fa8e7'), key: 'cost' }]"><template #default="{ item: row }"><template v-if="row.key === 'period'">{{ t('console.account.' + item.period) }}</template><UValue v-else-if="row.key === 'used'" :value="item.source?.usedPercent == null ? null : formatNumber(item.source.usedPercent) + '%'" /><UValue v-else-if="row.key === 'tokens'" :value="item.estimatedTokens" compact unit="Token" /><UValue v-else :value="item.estimatedUsd == null ? null : formatUsd(String(item.estimatedUsd))" /></template></DetailList>
        <p v-if="item.source" class="faint aq__hint">{{ item.source.label }} · {{ formatDate(item.source.observedAt) }} · {{ formatDate(item.source.resetAt) }}</p>
        <UNotice v-if="item.lowSample || item.incompleteCost || item.incompleteTokens" tone="warn">{{ t('console.account.forecastIncomplete') }}</UNotice>
      </template>
      <p class="faint aq__hint">{{ t('console.account.forecastHint') }}</p>
    </template>
    <template #footer><UButton :disabled="busy" @click="emit('close')">{{ t('console.close') }}</UButton><template v-if="kind === 'credits' && decision"><UButton @click="accept(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" @click="accept(true)">{{ t('console.reconcile.keepMine') }}</UButton></template><UButton v-else-if="kind === 'credits' && !reconcile && baseline?.capabilities.quotaCredits && autoCredits !== baseline.autoUseQuotaCredits" variant="primary" :loading="busy" @click="saveCredits">{{ t('console.save') }}</UButton><UButton v-if="kind === 'credits' && confirming" variant="danger" :disabled="!canConfirm" :loading="busy" @click="consume">{{ t('console.account.v96f2cb4f04') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
.aq__grid { margin-top: var(--space-3); }
.aq__toggles { margin-top: var(--space-3); }
.aq__hint { margin-top: var(--space-2); font-size: var(--fs-hint); }
.aq__card { display: flex; align-items: center; justify-content: space-between; gap: var(--space-3); margin-top: var(--space-3); padding: var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); }
.aq__card p { font-size: var(--text-xs); margin-top: 2px; }
</style>
