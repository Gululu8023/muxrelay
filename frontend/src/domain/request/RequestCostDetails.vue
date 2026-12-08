<script setup lang="ts">
import { computed } from 'vue'
import { UButton, UNotice } from '@/ui'
import type { UsageListRecord } from '@/api/modules/usage'
import { useUsageDetail } from './useUsageDetails'
import { count } from './requestColumns'
import { formatMoney, t } from '@/i18n'
const props = defineProps<{ row: UsageListRecord }>()
// 浮层内容仅在展开时挂载；读取请求时已保存的计费快照，不以现价重算历史。
const { data, loading, error, refresh } = useUsageDetail(() => props.row.id)
const billing = computed(() => data.value?.billing)
// 费用表各行是相加关系：输入费用只按不含缓存的普通输入计价，缓存读写另列，四行费用之和即小计。
// 用量列须与该行费用同一口径，故输入行用总输入减去缓存读写；任一项未知时显示未知，不按 0 补。
const uncachedInput = computed(() => {
  const k = data.value?.tokenDetails
  return k && k.inputTokens !== null && k.cachedInputTokens !== null && k.cacheWriteInputTokens !== null ? k.inputTokens - k.cachedInputTokens - k.cacheWriteInputTokens : null
})
const lines = computed(() => billing.value ? [
  { label: t('console.requests.v05f47276aa'), tokens: uncachedInput.value, price: billing.value.inputPriceDisplay, cost: billing.value.inputAmountDisplay },
  { label: t('console.requests.tokens.cachedInputTokens'), tokens: data.value?.tokenDetails.cachedInputTokens, price: billing.value.cacheReadPriceDisplay, cost: billing.value.cacheReadAmountDisplay },
  { label: t('console.requests.tokens.cacheWriteInputTokens'), tokens: data.value?.tokenDetails.cacheWriteInputTokens, price: billing.value.cacheWritePriceDisplay, cost: billing.value.cacheWriteAmountDisplay },
  { label: t('console.requests.tokens.outputTokens'), tokens: data.value?.tokenDetails.outputTokens, price: billing.value.outputPriceDisplay, cost: billing.value.outputAmountDisplay },
] : [])
</script>
<template>
  <div class="rt__detail">
    <b class="rt__detail-title">{{ t('console.requests.vbf9e857a24') }}</b>
    <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <p v-if="loading" class="faint">{{ t('console.loading') }}</p>
    <template v-else>
      <div class="rt__grid"><span class="faint">{{ t('console.requests.v79f326be44') }}</span><span class="faint">{{ t('console.requests.v42723e8b49') }}</span><span class="faint">{{ t('console.requests.v40ad6fbe30') }}</span><span class="faint">{{ t('console.dashboard.tabs.cost') }}</span><template v-for="line in lines" :key="line.label"><span>{{ line.label }}</span><span class="mono">{{ count(line.tokens) }}</span><span class="mono">{{ line.price }}</span><span class="mono">{{ line.cost }}</span></template></div>
      <div class="rt__kv is-total"><span>{{ t('console.requests.v007dff8e57') }}</span><b class="mono">{{ billing?.standardAmountDisplay ?? '—' }}</b></div>
      <div class="rt__kv"><span>{{ t('console.requests.billingFields.serviceTierDisplay') }}</span><span>{{ billing?.serviceTierDisplay ?? props.row.serviceTier ?? '—' }}</span></div>
      <div class="rt__kv"><span>{{ t('console.requests.v2a98418476') }}</span><span>{{ billing?.longContextBillingApplied != null ? t(billing.longContextBillingApplied ? 'console.requests.longContextApplied' : 'console.requests.longContextNotApplied') : '—' }}</span></div>
      <div class="rt__kv"><span>{{ t('console.requests.v7cc7c38ed1') }}</span><span class="mono">{{ billing?.multiplierDisplay ?? '—' }}</span></div>
      <div class="rt__kv is-total"><span>{{ t('console.dashboard.tabs.cost') }}</span><b class="mono">{{ props.row.costAmount === null || !props.row.costCurrency ? '—' : formatMoney(props.row.costAmount, props.row.costCurrency, 'exact') }}</b></div>
      <p class="rt__note">{{ t('console.requests.billingHint') }} {{ t('console.requests.costSources.' + props.row.costSource) }}</p>
    </template>
  </div>
</template>
<style scoped>
.rt__detail { display: grid; gap: 6px; min-width: 240px; font-size: var(--text-sm); user-select: text; }
.rt__detail-title { margin-bottom: 2px; }.rt__kv { display: flex; justify-content: space-between; gap: 16px; color: var(--text-2); }.rt__kv b { color: var(--text); font-weight: 600; }
.rt__kv.is-total { padding-top: 6px; border-top: 1px solid var(--line); color: var(--text); }.rt__grid { display: grid; grid-template-columns: auto auto auto auto; gap: 4px 14px; font-size: var(--text-xs); }.rt__grid > span:not(:nth-child(4n + 1)) { text-align: right; }
/* 单价是「$2.5 / 1M Token」形式的展示串，宽浮层下整行放得下，不折行以免与用量、费用错行 */
.rt__grid > span { white-space: nowrap; }.rt__note { margin: 2px 0 0; max-width: 380px; color: var(--text-3); font-size: var(--text-xs); line-height: 1.5; }
</style>
