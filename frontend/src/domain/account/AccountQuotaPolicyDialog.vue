<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UInput, UNotice, UToggleRow } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, getAccountDetail } from '@/api/modules/accounts'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { quotaWindowLabel } from './quotaWindowLabel'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const baseline = ref<Account | null>(null), latest = ref<Account | null>(null), limits = ref<Record<string, string>>({})
const autoCredits = ref(false), loading = ref(false), busy = ref(false), error = ref('')
const reconcile = ref<'conflict' | 'unknownResult' | null>(null)
let controller = new AbortController()
function policy(account: Account, quotaLimits = account.quotaLimits, autoUseQuotaCredits = account.autoUseQuotaCredits) {
  return {
    ...(account.capabilities.quotaLimitsSupported ? { quotaLimits } : {}),
    ...(account.capabilities.quotaCredits ? { autoUseQuotaCredits } : {}),
  }
}
type Policy = ReturnType<typeof policy>
function fill(account: Account, values = policy(account)) {
  baseline.value = account
  limits.value = Object.fromEntries(Object.entries(values.quotaLimits ?? {}).map(([key, value]) => [key, String(value)]))
  autoCredits.value = values.autoUseQuotaCredits ?? false
}
watch(() => props.account, value => {
  controller.abort(); controller = new AbortController()
  baseline.value = null; latest.value = null; error.value = ''; busy.value = false; loading.value = false; reconcile.value = null
  if (value) void load(false)
}, { immediate: true })
onScopeDispose(() => controller.abort())
function close() { if (!busy.value) { controller.abort(); emit('close') } }
const rows = computed(() => {
  // 窗口观测和上限配置可分别增删。三版的键都要参与核对，不能只取当前表单可见的窗口。
  const labels = new Map<string, string>()
  for (const account of [baseline.value, latest.value]) {
    for (const window of account?.quota.windows ?? []) if (window.accountWide) labels.set(window.key, quotaWindowLabel(window))
  }
  for (const source of [baseline.value?.quotaLimits, limits.value, latest.value?.quotaLimits]) {
    for (const key of Object.keys(source ?? {})) if (!labels.has(key)) labels.set(key, key)
  }
  return [...labels].map(([key, label]) => ({ key, label }))
})
async function load(check: boolean) {
  if (!props.account || loading.value) return
  const signal = controller.signal; loading.value = true; error.value = ''; latest.value = null
  try { const result = await getAccountDetail({ accountId: props.account.id }, { signal, silent: true }); if (!signal.aborted) { if (check) latest.value = result.account; else fill(result.account) } }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
// 接口整体替换 quotaLimits。留空从草稿删除该键，合并时只删除本地明确清空的上限。
const draft = computed(() => policy(baseline.value!, Object.fromEntries(Object.entries(limits.value)
  .filter(([, value]) => value !== '').map(([key, value]) => [key, Number(value)])), autoCredits.value))
const merged = computed(() => {
  if (!baseline.value || !latest.value) return null
  const current = policy(latest.value)
  const values = mergeConfig(policy(baseline.value), draft.value, current)
  const result = policy(latest.value, values.quotaLimits, values.autoUseQuotaCredits)
  return sameConfig(result, current) ? null : result
})
// merged 为空表示合并结果与最新值相同：已没有可保留的差异，底栏只给一个完成按钮
const resolved = computed(() => !!latest.value && !merged.value)
function view(values: Policy) {
  return {
    quotaLimits: values.quotaLimits && Object.fromEntries(rows.value.map(({ key }) => [key, values.quotaLimits?.[key] == null ? t('console.unlimited') : values.quotaLimits[key] + '%'])),
    autoUseQuotaCredits: values.autoUseQuotaCredits,
  }
}
const compareLabels = computed(() => ({ ...Object.fromEntries(rows.value.map(row => ['quotaLimits.' + row.key, row.label + t('console.account.v63fa2ab918')])), autoUseQuotaCredits: t('console.account.v804df535b3') }))
async function accept(keep: boolean) {
  if (!latest.value || loading.value || error.value) return
  if (!keep) { emit('saved'); close(); return }
  if (!merged.value) return
  fill(latest.value, merged.value)
  latest.value = null; reconcile.value = null; error.value = ''
  await save()
}
async function save() {
  if (!baseline.value || busy.value || reconcile.value) return
  if (Object.values(limits.value).some(value => value !== '' && !/^(?:[1-9]\d?|100)$/.test(value))) { error.value = t('console.account.policyInvalid'); return }
  const signal = controller.signal, account = baseline.value; busy.value = true; error.value = ''
  try {
    await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt },
      ...draft.value,
    }, { signal, silent: true })
    if (!signal.aborted) { emit('saved'); emit('close') }
  } catch (cause) {
    if (!signal.aborted) {
      if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status)) {
        error.value = operationError(cause); return
      }
      reconcile.value = cause instanceof ApiError && cause.status === 409 ? 'conflict' : 'unknownResult'
      void load(true)
    }
  } finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.policy')" size="md" @close="close">
    <UNotice v-if="!reconcile" tone="info">{{ t('console.account.policyHint') }}</UNotice><UNotice v-if="error && !reconcile" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!baseline" :loading="loading" @click="load(false)">{{ t('console.group.checkLatest') }}</UButton>
    <ReconcilePanel v-if="baseline && reconcile" :notice="resolved ? undefined : t(reconcile === 'conflict' ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice')" :loading="loading" :error="error" :updated-at="latest?.updatedAt" @retry="load(true)">
      <ConfigComparison v-if="latest" :keep-hint="!!merged" :baseline="view(policy(baseline))" :before="view(draft)" :after="view(policy(latest))" :labels="compareLabels" caption="" />
    </ReconcilePanel>
    <fieldset v-show="!reconcile" :disabled="busy || loading">
      <UFormGrid v-if="baseline?.capabilities.quotaLimitsSupported" class="aq__grid">
        <UField v-for="row in rows" :key="row.key" :label="row.label + t('console.account.v63fa2ab918')" :hint="t('console.account.v7119ef5c6d')">
          <UInput :model-value="limits[row.key] ?? ''" type="number" unit="%" unlimited-hint :aria-label="row.label" mono @update:model-value="value => limits[row.key] = value" />
        </UField>
      </UFormGrid>
      <div v-if="baseline?.capabilities.quotaCredits" class="aq__toggles"><UToggleRow v-model="autoCredits" :label="t('console.account.v804df535b3')" :description="t('console.account.va1a69bbd8b')" /></div>
    </fieldset>
    <template #footer>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <UButton v-if="!(baseline && reconcile)" :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton>
      <UButton v-if="baseline && reconcile && resolved" variant="primary" :disabled="loading || !!error" @click="accept(false)">{{ t('console.reconcile.done') }}</UButton>
      <template v-else-if="baseline && reconcile">
        <UButton :disabled="!latest || loading || !!error" @click="accept(false)">{{ t('console.reconcile.useLatest') }}</UButton>
        <UButton variant="primary" :disabled="!merged || loading || !!error" @click="accept(true)">{{ t('console.reconcile.keepMine') }}</UButton>
      </template>
      <UButton v-else variant="primary" :disabled="loading || !baseline || !!reconcile" :loading="busy" @click="save">{{ t('console.save') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>fieldset { border: 0; padding: 0; margin: 0; }.aq__grid { margin-top: var(--space-3); }.aq__toggles { margin-top: var(--space-3); }</style>
