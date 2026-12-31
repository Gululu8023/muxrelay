<script setup lang="ts">
import { computed, onScopeDispose, ref } from 'vue'
import { UButton, UDialog, UNotice } from '@/ui'
import RecordStats from '@/patterns/RecordStats.vue'
import type { Account, AccountQuotaForecast } from '@/api/modules/accounts'
import { getAccountQuotaForecast } from '@/api/modules/accounts'
import { accountLabel } from './accountLabel'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatNumber, formatUsd, t } from '@/i18n'
import { fmtCompact, fmtRelative, fmtUpdated } from '@/utils/format'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [] }>()
const { data: forecast, loading: forecastLoading, error: forecastError } = useRemoteData(signal => props.account ? getAccountQuotaForecast({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
// 只展示对应周期的真实窗口，不能把周、月之间的折算值当作独立额度。
const forecasts = computed(() => forecast.value?.forecasts.filter(item => !item.extrapolated) ?? [])
// 观测时间看数据是否新鲜，重置时间同时给出具体时刻与剩余时长；每分钟刷新相对时间。
const now = ref(Date.now()), forecastClock = setInterval(() => { now.value = Date.now() }, 60_000)
onScopeDispose(() => clearInterval(forecastClock))
function forecastStats(value: AccountQuotaForecast) {
  const monthly = value.period === 'monthly'
  return [
    { label: t(monthly ? 'console.account.forecastMonthlyTotal' : 'console.account.v31cd9d92a1'), value: value.estimatedTokens == null ? null : fmtCompact(value.estimatedTokens) + ' Token' },
    { label: t('console.account.v69798fa8e7'), value: value.estimatedUsd == null ? null : formatUsd(String(value.estimatedUsd)) },
    { label: t(monthly ? 'console.account.forecastMonthlyUsed' : 'console.account.forecastUsed'), value: value.source?.usedPercent == null ? null : formatNumber(value.source.usedPercent) + '%' },
  ]
}
// 样本较少或观测不完整时如实说明，接在底部说明之后，不单独占一条提示。
const forecastNote = computed(() => {
  const incomplete = forecasts.value.some(value => !value.unavailableReason && (value.lowSample || value.incompleteCost || value.incompleteTokens))
  return t(incomplete ? 'console.account.forecastHintIncomplete' : 'console.account.forecastHint')
})
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.forecast') + ' · ' + accountLabel(account)" size="md" @close="emit('close')">
    <UNotice v-if="forecastError" tone="danger">{{ forecastError }}</UNotice>
    <p v-if="forecastLoading">{{ t('console.loading') }}</p>
    <div v-for="item in forecasts" :key="item.period" class="aq__forecast">
      <p v-if="item.unavailableReason" class="aq__empty"><template v-if="item.source">{{ t('console.quotaWindow.' + item.period) }} · </template>{{ t('console.account.forecastReason.' + item.unavailableReason) }}</p>
      <template v-else>
        <RecordStats :items="forecastStats(item)" />
        <p v-if="item.source" class="faint aq__basis">{{ t('console.account.forecastBasis', { observed: fmtRelative(item.source.observedAt ? Date.parse(item.source.observedAt) : null, now) ?? '—', reset: fmtUpdated(item.source.resetAt), remaining: fmtRelative(Date.parse(item.source.resetAt), now) ?? '—' }) }}</p>
      </template>
    </div>
    <p class="faint aq__hint">{{ forecastNote }}</p>
    <template #footer><!-- 额度预测只供查看，关闭为主按钮 --><UButton variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
.aq__forecast + .aq__forecast { margin-top: var(--space-4); }
.aq__hint { margin-top: var(--space-2); font-size: var(--fs-hint); }
.aq__basis { margin: var(--space-2) 0 0; font-size: var(--text-xs); }
.aq__empty { margin: 0; padding: var(--space-5) 0; text-align: center; color: var(--text-2); font-size: var(--text-sm); }
</style>
