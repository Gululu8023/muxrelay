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
import { Info, RefreshCw } from '@lucide/vue'
import { UBadge, UButton, UDialog, UIconButton, UNotice, USkeleton, USwitch } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, consumeAccountResetCredit, getAccountDetail, getAccountResetCreditAutomation, getAccountResetCredits, setAccountResetCreditAutomation } from '@/api/modules/accounts'
import { getPendingAccountResetCredit, resolveAccountResetCredit } from '@/api/modules/accounts/reset-credits'
import { ApiError } from '@/api/request'
import { useConfirm } from '@/composables/useConfirm'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import { formatDate, i18n, t } from '@/i18n'
import { operationError } from '@/utils/errors'
import { accountLabel } from './accountLabel'
import { canUseCredit, creditBadge, creditResultText, creditScope, creditTitle } from './resetCredit'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const { push } = useToast(), { confirm } = useConfirm()
// 失败和未使用的结果需要读完，停留时间比成功提示长。
const pushIssue = (text: string, tone: 'warning' | 'danger' = 'danger') => push(text, tone, 6000)
const busy = ref<'use' | 'resolve' | 'auto' | 'points' | null>(null)
// 正在确认的卡：undefined 表示未选卡，null 表示由上游选卡，不能占用真实卡号（例如 "auto"）。
const creditId = ref<string | null>()
const previous = ref<Redemption>(), baseline = ref<Account | null>(null), points = ref(false), auto = ref(false)
let controller = new AbortController()
watch(() => props.account, account => {
  controller.abort(); controller = new AbortController(); busy.value = null; creditId.value = undefined
  previous.value = account ? pendingRedemptions.get(account.id) : undefined
  baseline.value = account; points.value = account?.autoUseQuotaCredits ?? false
}, { immediate: true })
onScopeDispose(() => controller.abort())

const { data: snapshot, pending: readingCredits, error: creditError, refresh: readCredits } = useRemoteData(async signal => {
  const account = props.account
  if (!account) return null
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
const { data: automation, pending: readingAutomation, error: automationError, refresh: readAutomation } = useRemoteData(signal => props.account?.capabilities.resetCreditAutomation ? getAccountResetCreditAutomation({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
watch(automation, value => { auto.value = value?.enabled ?? false })
// 查询库存会让服务端重排自动使用计划，须等库存读完再读计划，否则拿到的仍是旧时间。
let automationStale = false
function reload() { automationStale = true; readCredits() }
watch(readingCredits, reading => {
  if (reading || !automationStale) return
  automationStale = false; readAutomation()
})

// 刷新期间继续显示旧库存以免内容跳动，但按钮全部禁用，只有读取成功的结果能用于兑换和核对。
const shown = computed(() => creditError.value ? null : snapshot.value)
const credits = computed(() => shown.value?.credits)
const pending = computed(() => shown.value?.pending)
const cards = computed(() => {
  if (!credits.value) return []
  if (!credits.value.credits.length && credits.value.availableCount) return [{ id: null, title: t('console.account.automaticCredit'), usable: true, badge: null, scope: null, meta: t('console.account.automaticCreditHint'), counted: false }]
  return credits.value.credits.map(credit => ({
    id: credit.id, title: creditTitle(credit), usable: canUseCredit(credit), badge: creditBadge(credit), scope: creditScope(credit), counted: credit.remaining != null,
    meta: (credit.remaining ? t('console.account.creditRemaining', { count: credit.remaining }) + ' · ' : '')
      + (credit.expiresAt ? t('console.account.creditExpiresAt', { time: formatDate(credit.expiresAt) }) : t('console.account.creditNoExpiry')),
  })).sort((a, b) => Number(b.usable) - Number(a.usable))
})
// 自动使用结果未确认时服务端会以 409 拒绝手动兑换；此时重试还会清掉上次的兑换标识，所以一并禁用。
const autoPending = computed(() => automation.value?.lastResult === 'pending')
const idle = computed(() => !busy.value && !readingCredits.value)
const ready = computed(() => idle.value && !!credits.value && !pending.value && !autoPending.value)
const canChoose = computed(() => ready.value && !previous.value)
// 同一时间只显示一条提示，只用于需要处理的情况，每条都有一个按钮；操作结果走右上角的短暂提示。
const notice = computed(() => {
  if (pending.value) return { tone: 'warn' as const, text: t('console.account.creditPending'), action: t('console.account.creditVerified'), hint: undefined, disabled: !idle.value, run: resolveRedemption }
  if (autoPending.value) return { tone: 'warn' as const, text: t('console.account.creditAutoPending'), action: t('console.refresh'), hint: undefined, disabled: !idle.value, run: reload }
  const error = creditError.value || shown.value?.inventoryError
  if (error) return { tone: 'danger' as const, text: error, action: t('console.retry'), hint: undefined, disabled: !idle.value, run: reload }
  // 结果未知时沿用原兑换标识核对，不能让用户当作再用一张卡。
  if (previous.value) return { tone: 'warn' as const, text: t('console.account.creditUnknown'), action: t('console.account.creditRetry'), hint: t('console.account.creditUnknownHint'), disabled: !ready.value, run: consume }
  if (automationError.value) return { tone: 'danger' as const, text: automationError.value, action: t('console.retry'), hint: undefined, disabled: !idle.value, run: readAutomation }
  return null
})
watch(credits, value => {
  if (!value || creditId.value === undefined || cards.value.some(card => card.id === creditId.value && card.usable)) return
  creditId.value = undefined
  pushIssue(t('console.account.creditChanged'), 'warning')
})

async function consume() {
  if (!props.account || !ready.value) return
  let request = previous.value
  if (!request) {
    if (creditId.value === undefined) return
    // 确认期间可能已过期，Date.now() 的变化不会使计算属性重新求值。
    const credit = credits.value?.credits.find(item => item.id === creditId.value)
    if (credit && !canUseCredit(credit)) {
      creditId.value = undefined
      pushIssue(t('console.account.creditExpired'), 'warning')
      reload()
      return
    }
    request = { id: newRedemptionId(), creditId: creditId.value }
  }
  busy.value = 'use'
  const signal = controller.signal, accountId = props.account.id
  try {
    pendingRedemptions.set(accountId, request)
    const { code } = await consumeAccountResetCredit({ accountId, creditId: request.creditId ?? undefined, redeemRequestId: request.id }, { signal, silent: true })
    if (signal.aborted) return
    pendingRedemptions.delete(accountId)
    if (code === 'reset') push(creditResultText(code), 'success')
    else pushIssue(creditResultText(code), 'warning')
    emit('changed')
  } catch (cause) {
    if (signal.aborted) return
    // 50201 是上游明确拒绝（虽为 HTTP 502），卡没有被使用；50202、超时和断连才算结果未知，由提示条说明。
    if (cause instanceof ApiError && (cause.code === 50201 || (cause.status >= 400 && cause.status < 500 && cause.status !== 408))) {
      pendingRedemptions.delete(accountId)
      pushIssue(t('console.account.creditRejected', { reason: operationError(cause) }))
    }
  } finally {
    if (!signal.aborted) { previous.value = pendingRedemptions.get(accountId); creditId.value = undefined; busy.value = null; reload() }
  }
}
async function resolveRedemption() {
  const target = pending.value, signal = controller.signal, accountId = props.account?.id
  if (!accountId || !target || !idle.value) return
  if (!await confirm({ title: t('console.account.creditResolveTitle'), message: t('console.account.creditResolveHint'), confirmText: t('console.account.creditResolve') })) return
  // 人工核对只对确认时看到的那条记录有效，期间换成另一笔时须重新核对。
  if (signal.aborted || !idle.value || pending.value?.requestId !== target.requestId) return
  busy.value = 'resolve'
  try {
    await resolveAccountResetCredit({ accountId, redeemRequestId: target.requestId, confirm: 'verified_upstream' }, { signal, silent: true })
    if (signal.aborted) return
    if (previous.value?.id === target.requestId) { pendingRedemptions.delete(accountId); previous.value = undefined }
    push(t('console.account.creditResumed'), 'success')
    emit('changed')
  } catch (cause) { if (!signal.aborted) pushIssue(operationError(cause)) }
  finally { if (!signal.aborted) { busy.value = null; reload() } }
}

const autoText = computed(() => {
  const state = automation.value
  if (!state) return t(readingAutomation.value ? 'console.loading' : 'console.account.autoUnavailable')
  if (state.weeklyTriggerRemainingPercent !== null) return t('console.account.autoWeekly', { percent: state.weeklyTriggerRemainingPercent })
  return state.nextConsumeAt ? t('console.account.autoExpiryNext', { minutes: state.leadMinutes, time: formatDate(state.nextConsumeAt) }) : t('console.account.autoExpiry', { minutes: state.leadMinutes })
})
const autoHint = computed(() => {
  const state = automation.value, lines = [t('console.account.va221340eab')]
  if (state?.weeklyTriggerRemainingPercent === null) lines.push(t('console.account.autoLimitHint'))
  if (state?.nextDiscoveryAt) lines.push(t('console.account.nextDiscovery') + ' · ' + formatDate(state.nextDiscoveryAt))
  if (state?.lastResult) lines.push(t('console.account.creditResult', { result: creditResultText(state.lastResult) }))
  return lines.join('\n')
})
async function saveAuto() {
  if (!props.account || busy.value) return
  const signal = controller.signal, enabled = auto.value
  busy.value = 'auto'
  try {
    await setAccountResetCreditAutomation({ accountId: props.account.id, enabled }, { signal, silent: true })
    if (!signal.aborted) push(t(enabled ? 'console.account.autoEnabled' : 'console.account.autoDisabled'), 'success')
  } catch (cause) { if (!signal.aborted) { auto.value = !enabled; pushIssue(operationError(cause)) } }
  finally {
    // 失败也要重读：超时或断连时设置可能已经生效，开关须以服务端状态为准。
    if (!signal.aborted) { busy.value = null; readAutomation() }
  }
}
const balance = computed(() => {
  const value = baseline.value?.quota.credits
  if (value?.unlimited) return t('console.unlimited')
  if (value?.balance == null) return t('console.unknown')
  const amount = Number(value.balance)
  // 舍入后会显示成 0 的非零余额保留原值，避免误以为已经用完。
  return !Number.isFinite(amount) || (amount !== 0 && Math.abs(amount) < 0.01) ? value.balance : new Intl.NumberFormat(i18n.global.locale.value, { maximumFractionDigits: 2 }).format(amount)
})
async function savePoints() {
  const account = baseline.value
  if (!account || busy.value) return
  const signal = controller.signal, enabled = points.value
  let saved = false
  busy.value = 'points'
  try {
    await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt }, autoUseQuotaCredits: enabled }, { signal, silent: true })
    if (signal.aborted) return
    saved = true
    push(t(enabled ? 'console.account.pointsEnabled' : 'console.account.pointsDisabled'), 'success')
    emit('changed')
  } catch (cause) {
    if (signal.aborted) return
    points.value = !enabled
    // 只有一个开关，冲突时直接换成最新状态，由用户决定要不要再切换，不展开对比。
    pushIssue(cause instanceof ApiError && cause.status === 409 ? t('console.account.pointsConflict') : operationError(cause))
  }
  // 成功后取新版本号供下次保存；冲突或结果未知时以服务端状态为准。
  try {
    const { account: latest } = await getAccountDetail({ accountId: account.id }, { signal, silent: true })
    if (!signal.aborted) { baseline.value = latest; points.value = latest.autoUseQuotaCredits }
  } catch (cause) { if (!signal.aborted) pushIssue(saved ? t('console.account.autoCreditsSaved') : operationError(cause)) }
  finally { if (!signal.aborted) busy.value = null }
}
function close() {
  if (busy.value) push(t('console.account.creditBusy'))
  else emit('close')
}
</script>
<template>
  <UDialog :open="!!account" :title="t(account?.capabilities.quotaCredits ? 'console.account.v1240a7f861' : 'console.account.credits') + ' · ' + accountLabel(account)" size="md" @close="close">
    <div v-if="account" class="rc" :class="{ 'is-compact': !account.capabilities.quotaCredits && !account.capabilities.resetCreditAutomation }">
      <header class="rc__head">
        <!-- Claude 的一项权益可用多次，数量按剩余次数合计，不是卡片张数 -->
        <span>{{ t(account.provider === 'anthropic' ? 'console.account.creditCount' : 'console.account.v5097ca17a9') }}</span>
        <USkeleton v-if="readingCredits && !snapshot" width="1.5em" /><b v-else>{{ credits?.availableCount ?? '—' }}</b>
        <UIconButton :label="t('console.refresh')" size="sm" :disabled="!idle" @click="reload"><RefreshCw :size="15" :class="{ 'is-spin': readingCredits }" /></UIconButton>
      </header>
      <div class="rc__body">
        <UNotice v-if="notice" :tone="notice.tone" class="rc__notice">{{ notice.text }}<template #actions><UButton size="sm" :title="notice.hint" :loading="busy === 'resolve' || (busy === 'use' && !!previous)" :disabled="notice.disabled" @click="notice.run">{{ notice.action }}</UButton></template></UNotice>
        <ul v-if="cards.length" class="rc__list">
          <li v-for="card in cards" :key="card.id ?? ''" :class="{ 'is-off': !card.usable }">
            <div class="rc__info">
              <div class="rc__title"><b>{{ card.title }}</b><UBadge v-if="card.badge" :tone="card.badge.tone">{{ card.badge.label }}</UBadge></div>
              <p v-if="card.scope?.text" :title="card.scope.title">{{ card.scope.text }}</p>
              <!-- 确认时原地替换这一行和右侧按钮，行高不变 -->
              <p v-if="creditId === card.id" class="is-warn">{{ t(card.counted ? 'console.account.creditsHintUses' : 'console.account.creditsHint') }}</p>
              <p v-else>{{ card.meta }}</p>
            </div>
            <template v-if="creditId === card.id">
              <UButton size="sm" :disabled="!!busy" @click="creditId = undefined">{{ t('console.cancel') }}</UButton>
              <UButton size="sm" variant="danger" :loading="busy === 'use'" :disabled="!canChoose" @click="consume">{{ t('console.account.v96f2cb4f04') }}</UButton>
            </template>
            <UButton v-else-if="card.usable && account.capabilities.consumeResetCredit" size="sm" :disabled="!canChoose" @click="creditId = card.id">{{ t('console.account.ve9424b9cfe') }}</UButton>
          </li>
        </ul>
        <div v-else-if="readingCredits && !snapshot" class="rc__loading"><USkeleton v-for="i in 2" :key="i" height="58px" /></div>
        <p v-else class="rc__empty">{{ t(credits ? 'console.account.creditEmpty' : 'console.account.creditInventoryUnknown') }}</p>
        <p v-if="!account.capabilities.consumeResetCredit" class="rc__note">{{ t('console.account.v079638758a') }}</p>
      </div>
      <div v-if="account.capabilities.resetCreditAutomation" class="rc__row">
        <div><b>{{ t('console.account.creditAutomation') }}<span class="rc__hint" role="img" :aria-label="autoHint" :title="autoHint"><Info :size="13" /></span></b><p>{{ autoText }}</p></div>
        <USwitch v-model="auto" :label="t('console.account.creditAutomation')" :disabled="!!busy || readingAutomation || !automation || !!automationError" @update:model-value="saveAuto" />
      </div>
      <div v-if="account.capabilities.quotaCredits" class="rc__row">
        <div><b>{{ t('console.account.v804df535b3') }}</b><p :title="baseline?.quota.credits?.balance ?? undefined">{{ t('console.account.pointsBalance', { balance }) }}</p></div>
        <USwitch v-model="points" :label="t('console.account.v804df535b3')" :disabled="!!busy" @update:model-value="savePoints" />
      </div>
    </div>
    <template #footer><UButton :disabled="!!busy" @click="close">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
/* 卡片区固定高度，刚好放下三张两行卡片（或提示加两张），更多时只滚动这一块，窗口高度不随内容变化；矮屏时随窗口收缩 */
.rc { --rc-other: 320px; }
.rc.is-compact { --rc-other: 190px; }
.rc p { margin: 0; }
.rc__head { display: flex; align-items: center; gap: var(--space-2); margin-bottom: var(--space-2); }
.rc__head > span:first-child { color: var(--text-2); }
.rc__head > b { font-weight: 650; }
.rc__head > .u-ib { margin-left: auto; }
.rc__body { height: clamp(96px, calc(85vh - var(--rc-other)), 192px); overflow: auto; display: flex; flex-direction: column; gap: var(--space-2); }
.rc__notice { flex: none; align-items: center; }
.rc__list { flex: none; margin: 0; padding: 0; list-style: none; border: 1px solid var(--line); border-radius: var(--radius-md); overflow: hidden; }
.rc__list li { display: flex; align-items: center; gap: var(--space-2); padding: 10px var(--space-3); }
.rc__list li + li { border-top: 1px solid var(--line); }
.rc__info { flex: 1; min-width: 0; display: grid; gap: 2px; overflow-wrap: anywhere; }
.rc__info p, .rc__row p { color: var(--text-2); font-size: var(--text-sm); }
.rc__info p.is-warn { color: var(--warn); }
.rc__title { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-2); min-height: 22px; }
.rc__title b, .rc__row b { font-weight: 600; }
.is-off .rc__title b, .is-off .rc__info p { color: var(--text-3); }
.rc__loading { display: grid; gap: var(--space-2); }
.rc .rc__empty { margin: auto; color: var(--text-2); font-size: var(--text-sm); }
.rc__note { color: var(--text-2); font-size: var(--text-sm); }
.rc__row { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); padding: var(--space-3) 0; border-top: 1px solid var(--line); }
.rc__body + .rc__row { margin-top: var(--space-3); }
.rc__row:last-child { padding-bottom: 0; }
.rc__row b { display: flex; align-items: center; gap: 5px; }
.rc__row p { margin-top: 2px; }
.rc__hint { display: inline-flex; color: var(--text-3); cursor: pointer; }
.rc__hint:hover { color: var(--text-2); }
.is-spin { animation: spin 0.8s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
