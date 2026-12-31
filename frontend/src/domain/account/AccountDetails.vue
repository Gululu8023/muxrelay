<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UIconButton, UNotice, UTable, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { ChartNoAxesCombined, RefreshCw, SlidersHorizontal, Ticket, UserRound } from '@lucide/vue'
import ExpandColumns from '@/patterns/ExpandColumns.vue'
import ExpandSection from '@/patterns/ExpandSection.vue'
import QuotaWindows from './QuotaWindows.vue'
import PlanTag from '@/domain/shared/PlanTag.vue'
import { fmtPercent } from '@/utils/format'
import type { Account } from '@/api/modules/accounts'
import { getAccountDetail, refreshAccountQuota } from '@/api/modules/accounts'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatMoney, t } from '@/i18n'
import { operationError } from '@/utils/errors'
const props = defineProps<{ account: Account }>()
const emit = defineEmits<{ changed: [], policy: [], inspect: [kind: 'models' | 'profile' | 'forecast' | 'credits' | 'concurrency'] }>()
const { data, error, loading, refresh } = useRemoteData(signal => getAccountDetail({ accountId: props.account.id }, { signal, silent: true }))
// 弹窗等处的改动只会刷新列表，同一账号拿到新行数据时重读详情，否则展开区仍显示旧额度；换账号时由查询自身重读并清空。
watch(() => props.account, (account, before) => { if (account.id === before.id) refresh() })
const refreshing = ref(false), actionError = ref('')
let controller = new AbortController()
watch(() => props.account.id, () => { controller.abort(); controller = new AbortController(); refreshing.value = false; actionError.value = '' })
onScopeDispose(() => controller.abort())
async function refreshQuota() {
  if (refreshing.value) return
  refreshing.value = true; actionError.value = ''
  const signal = controller.signal
  try { await refreshAccountQuota({ accountId: props.account.id }, { signal, silent: true }); if (!signal.aborted) { refresh(); emit('changed') } }
  catch (cause) { if (!signal.aborted) actionError.value = operationError(cause) }
  finally { if (!signal.aborted) refreshing.value = false }
}

const current = computed(() => data.value?.account ?? props.account)
const cap = computed(() => ({ profile: current.value.capabilities.basicProfile || current.value.capabilities.profile || current.value.capabilities.subscription, quotaLimits: current.value.capabilities.quotaLimitsSupported || current.value.capabilities.quotaCredits, resetCredits: current.value.capabilities.resetCredits, quotaCredits: current.value.capabilities.quotaCredits, forecast: current.value.capabilities.quotaForecast, quotaRefresh: current.value.capabilities.quotaRefresh }))
const hasActions = computed(() => Object.values(cap.value).some(Boolean))
const mix = computed(() => {
  const usage = current.value.usage
  // 账本输入已含缓存读写、输出已含推理，子项不能与父项相加；各字段又只在各自已知的请求上累计，也不能相减构造普通输入或非推理输出。
  // 因此占比只算输入与输出两个一级项，缓存与推理缩进在所属父项下只列数值。
  const denominator = usage.inputTokens !== null && usage.outputTokens !== null ? usage.inputTokens + usage.outputTokens : null
  const share = (value: number | null) => denominator && value !== null ? value / denominator * 100 : null
  const inInput = t('console.account.includedInInput'), inOutput = t('console.account.includedInOutput')
  const rows = [{ key: 'input', label: t('console.key.inputTokens'), value: usage.inputTokens, pct: share(usage.inputTokens), tone: 'var(--accent)', sub: null },
    { key: 'cacheRead', label: t('console.key.cachedTokens'), value: usage.cachedInputTokens, pct: null, tone: null, sub: inInput },
    { key: 'cacheWrite', label: t('console.key.cacheWriteTokens'), value: usage.cacheWriteInputTokens, pct: null, tone: null, sub: inInput },
    { key: 'output', label: t('console.key.outputTokens'), value: usage.outputTokens, pct: share(usage.outputTokens), tone: 'var(--warn-solid)', sub: null },
    { key: 'reasoning', label: t('console.key.reasoningTokens'), value: usage.reasoningOutputTokens, pct: null, tone: null, sub: inOutput }]
  return { total: usage.totalTokens, rows }
})
// 向下取整到一位小数，先按数值大小补偿浮点边界误差（如 58% 算成 57.999…）；非零但不足 0.1% 显示 <0.1%。
const pctLabel = (pct: number) => pct > 0 && pct < 0.1 ? '<0.1%' : fmtPercent(Math.floor((pct + Number.EPSILON * pct) * 10) / 10, 1)
// 数值列给窄基准宽：默认 120px 时六列合计超过 1920 屏下的栏宽，费用列会被挤进横向滚动区。
const columns = computed<TableColumn[]>(() => [{ key: 'model', label: t('console.account.models'), width: '24%' }, { key: 'calls', label: t('console.account.requests'), width: '72px', kind: 'number' }, { key: 'successRate', label: t('console.account.successRate'), width: '72px', kind: 'number' }, { key: 'tokens', label: t('console.account.prototype.inputOutput'), width: '150px', kind: 'number' }, { key: 'cache', label: t('console.key.cachedTokens'), width: '88px', kind: 'number' }, { key: 'costUsd', label: t('console.account.cost'), width: '96px', kind: 'number' }])
const modelRows = computed(() => [...current.value.usage.models].sort((a,b) => (b.totalTokens ?? -1) - (a.totalTokens ?? -1)).map(model => ({ ...model, id: model.model, calls: model.requestCount, input: model.inputTokens, output: model.outputTokens, cache: model.cachedInputTokens, costUsd: model.billingAmountUsd })))
</script>
<template>
  <div class="ad">
    <UNotice v-if="error || actionError" tone="danger">{{ error || actionError }}</UNotice>
    <!-- 展开区用分栏而非卡片：栏标题与分段标题同级，不压过所在行；
         三栏正文固定同一高度，加载骨架、空数据与模型增多时整行展开区都不伸缩，多出的模型在栏内滚动 -->
    <ExpandColumns cols="minmax(280px, 1.1fr) minmax(220px, 0.8fr) minmax(420px, 1.7fr)">
      <ExpandSection :title="t('console.account.v55f721d677')" fixed>
        <template #actions>
          <template v-if="hasActions">
            <UIconButton v-if="cap.profile" :label="t('console.account.v74fc7b0f71')" size="sm" @click="emit('inspect', 'profile')"><UserRound :size="15" /></UIconButton>
            <UIconButton v-if="cap.quotaLimits" :label="t('console.account.v56105c52e5')" size="sm" @click="emit('policy')"><SlidersHorizontal :size="15" /></UIconButton>
            <UIconButton v-if="cap.resetCredits" :label="t(cap.quotaCredits ? 'console.account.v1240a7f861' : 'console.account.credits')" size="sm" @click="emit('inspect', 'credits')"><Ticket :size="15" /></UIconButton>
            <UIconButton v-if="cap.forecast" :label="t('console.account.forecast')" size="sm" @click="emit('inspect', 'forecast')"><ChartNoAxesCombined :size="15" /></UIconButton>
            <UIconButton v-if="cap.quotaRefresh" :label="t('console.account.refreshQuota')" size="sm" :disabled="refreshing" @click="refreshQuota"><RefreshCw :size="15" :class="{ 'is-spin': refreshing }" /></UIconButton>
          </template>
        </template>
        <div class="ad__meta">
          <!-- 与列表订阅列同一套胶囊：API Key 上游没有订阅套餐，显示固定的 API 胶囊；OAuth 缺套餐时仍如实显示后端的「未知套餐」 -->
          <PlanTag v-if="!current.planType && current.authenticationKind === 'api_key'" plan="API" tint="info" strong />
          <PlanTag v-else-if="current.planTypeDisplay" :plan="current.planTypeDisplay" />
          <span class="faint">{{ t('console.account.v51eb6ded09') }} {{ current.quota.refreshedAtDisplay ?? '—' }}</span>
        </div>
        <QuotaWindows :account="current" />
      </ExpandSection>

      <ExpandSection :title="t('console.account.v4b8ca5a55a')" :description="t('console.account.v5be8e6a398')" fixed>
        <div class="ad__bar" role="img" :aria-label="t('console.account.vd6c18a241d')">
          <i v-for="r in mix.rows" v-show="r.pct" :key="r.key" :style="{ width: `${r.pct ?? 0}%`, background: r.tone ?? undefined }" />
        </div>
        <ul class="ad__mix">
          <!-- 子项已包含在上方父项中：缩进、无色块、不计占比，悬停说明从属关系 -->
          <li v-for="r in mix.rows" :key="r.key" :class="{ 'is-sub': r.sub }" :title="r.sub ?? undefined">
            <i :style="{ background: r.tone ?? 'transparent' }" />
            <span>{{ r.label }}</span>
            <b class="mono"><UValue :value="r.value" compact :unknown-hint="t('console.account.ve48c55c27e')" /></b>
            <span class="faint mono">{{ r.pct != null ? pctLabel(r.pct) : '' }}</span>
          </li>
        </ul>
      </ExpandSection>

      <ExpandSection :title="t('console.account.ve40294c6cb')" fixed>
        <template #description>
          <i18n-t keypath="console.account.v64a34b938d" scope="global"><template #value0><UValue :value="mix.total" compact /></template></i18n-t>
        </template>
        <!-- 列表行已带模型用量，详情加载期间沿用它；只有暂无数据时才显示骨架，避免已有数据闪成骨架 -->
        <UTable :columns="columns" :rows="modelRows" :loading="loading && !modelRows.length" :interactive="false" row-height="36px">
          <template #cell-model="{ row }"><span class="mono">{{ row.model }}</span></template>
          <template #cell-calls="{ row }"><span class="mono">{{ row.calls }}</span></template>
          <template #cell-successRate="{ row }"><span class="mono" :class="row.successRate !== null && row.successRate < 95 ? 'is-warn' : ''">{{ row.successRate === null ? '—' : fmtPercent(row.successRate, 0) }}</span></template>
          <template #cell-tokens="{ row }"><span class="mono"><UValue :value="row.input" compact /> / <UValue :value="row.output" compact /></span></template>
          <template #cell-cache="{ row }"><UValue :value="row.cache" compact :unknown-hint="t('console.account.v0db23a12a7')" /></template>
          <template #cell-costUsd="{ row }"><UValue :value="row.costUsd === null ? null : formatMoney(row.costUsd, 'USD')" :unknown-hint="t('common.vbf282059b8')" /></template>
          <template #empty><p class="ad__none faint">{{ t('console.account.ve9ae879887') }}</p></template>
        </UTable>
      </ExpandSection>
    </ExpandColumns>

  </div>
</template>
<style scoped>
.ad { display: grid; gap: var(--space-3); }
.ad__meta { display: flex; align-items: center; gap: var(--space-2); margin-bottom: var(--space-3); font-size: var(--text-xs); }
.ad__forecast { margin-top: var(--space-3); font-size: var(--text-sm); color: var(--text-2); }
.ad__forecast.is-warn, .is-warn { color: var(--warn); }
.ad__bar { display: flex; height: 8px; border-radius: var(--radius-pill); overflow: hidden; background: var(--progress-track); margin-bottom: var(--space-3); }
.ad__bar i { height: 100%; }
.ad__mix { margin: 0; padding: 0; list-style: none; display: grid; gap: 6px; font-size: var(--text-sm); }
.ad__mix li { display: grid; grid-template-columns: 8px 1fr auto 44px; align-items: center; gap: 8px; }
.ad__mix li > i { width: 8px; height: 8px; border-radius: 2px; }
.ad__mix li.is-sub > span:nth-child(2) { padding-left: 12px; color: var(--text-3); }
.ad__mix li.is-sub > b { color: var(--text-2); font-weight: inherit; }
.ad__mix li > span:last-child { text-align: right; font-size: var(--text-xs); }
.ad__none { padding: var(--space-4); text-align: center; font-size: var(--text-sm); }
.ad__log { margin: 0; padding: var(--space-3); list-style: none; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); font-size: var(--text-xs); display: grid; gap: 4px; }
.ad__log li { display: flex; gap: 10px; }
.is-ok { color: var(--ok); }
.is-bad { color: var(--danger); }
.is-spin { animation: spin 0.8s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
