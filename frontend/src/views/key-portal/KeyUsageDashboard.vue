<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { LogOut, PlugZap } from '@lucide/vue'
import { UAreaChart, UButton, UCard, UEmpty, UNotice, UPagination, UProgress, USegmented, USkeleton, UTable, UTabs, UUnlimited, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { BRAND } from '@/brand/brand'
import BrandLogo from '@/brand/BrandLogo.vue'
import ThemeToggle from '@/layout/ThemeToggle.vue'
import LocaleSwitch from '@/layout/LocaleSwitch.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { keyAvailability } from '@/domain/key/keyAvailability'
import { keyBudgetWindows } from '@/domain/key/budgetWindows'
import KeyUseDialog from '@/domain/key/KeyUseDialog.vue'
import RecordDialog from '@/patterns/RecordDialog.vue'
import RecordStats from '@/patterns/RecordStats.vue'
import { getKeyUsageOverview, getKeyUsageRecords, getKeyUsageRecord } from '@/api/modules/key-usage'
import type { KeyUsageQuery, KeyUsageRecord, KeyUsageRecordKind, KeyUsageRecordSummary, KeyTokenField } from '@/api/modules/key-usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { useAuthStore } from '@/stores/modules/auth'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, formatMoney, formatUsd, t } from '@/i18n'
import { fmtCompact, fmtDateTime, fmtMs, fmtPercent } from '@/utils/format'
const auth = useAuthStore()
const page = ref(1), anchor = ref(Date.now()), configuring = ref(false), logoutError = ref(''), selectedId = ref<string | null>(null)
// 时间范围同时作用于用量统计、趋势与请求记录，三者口径一致；限额窗口按结算周期独立计算，不随之变化。
const period = ref<KeyUsageQuery['period']>('today'), kind = ref<KeyUsageRecordKind>('all')
const query = computed(() => ({ period: period.value, asOf: anchor.value }))
watch([period, kind], () => { page.value = 1; selectedId.value = null })
const periods = computed(() => (['today', '7d', '30d'] as const).map(value => ({ value, label: t('console.portal.period.' + value) })))
const kinds = computed(() => (['all', 'success', 'error'] as const).map(value => ({ value, label: t('console.portal.kind.' + value) })))
const { data: overview, loading, pending: overviewPending, error } = useRemoteData(signal => getKeyUsageOverview(query.value, { signal, silent: true, retry: false }), { key: () => 'overview' + period.value })
const state = computed(() => overview.value ? keyAvailability(overview.value.key) : null)
const budgets = computed(() => overview.value ? keyBudgetWindows(overview.value.key) : [])
const { data: records, loading: recordsLoading, pending: recordsPending, error: recordsError } = useRemoteData(signal => getKeyUsageRecords({ ...query.value, kind: kind.value, currentPage: page.value, pageSize: 12 }, { signal, silent: true, retry: false }), { key: () => [period.value, kind.value, page.value].join('|') })
const { data: selected, loading: detailLoading, error: detailError, refresh: refreshDetail } = useRemoteData(signal => selectedId.value ? getKeyUsageRecord({ id: selectedId.value, ...query.value }, { signal, silent: true }) : Promise.resolve(null))
// 真实轮询只推进同一屏幕的共享锚点；分页不会改变查询时间范围。
let poll: ReturnType<typeof setTimeout> | undefined
function schedule() {
  clearTimeout(poll)
  if (!document.hidden && !overviewPending.value && !recordsPending.value && selectedId.value === null && !configuring.value) poll = setTimeout(() => { anchor.value = Date.now() }, 30_000)
}
watch([overviewPending, recordsPending, selectedId, configuring], schedule, { immediate: true })
function visible() { clearTimeout(poll); if (!document.hidden) { if (Date.now() - anchor.value >= 30_000 && !overviewPending.value && !recordsPending.value && !selectedId.value && !configuring.value) anchor.value = Date.now(); else schedule() } }
document.addEventListener('visibilitychange', visible)
onScopeDispose(() => { clearTimeout(poll); document.removeEventListener('visibilitychange', visible) })
async function logout() { logoutError.value = ''; try { await auth.logout() } catch (cause) { logoutError.value = operationError(cause) } }
const columns = computed<TableColumn[]>(() => [
  { key: 'createdAt', label: t('console.portal.time'), width: '172px', kind: 'time' },
  { key: 'model', label: t('console.portal.model'), width: '24%' },
  { key: 'status', label: t('console.portal.status'), minWidth: '280px' },
  { key: 'tokens', label: 'Token', width: '100px', kind: 'number' },
  { key: 'cost', label: t('console.dashboard.tabs.cost'), width: '100px', kind: 'number' },
])
const tokenFields: KeyTokenField[] = ['inputTokens', 'outputTokens', 'cachedInputTokens', 'cacheWriteInputTokens', 'reasoningOutputTokens', 'imageInputTokens', 'imageOutputTokens', 'totalTokens']
const statusTones = { success: 'ok', error: 'danger', incomplete: 'warn', cancelled: 'neutral', running: 'info', unknown: 'neutral' } as const
const duration = (value: number) => fmtMs(value)
// 记录详情：与管理端同一套记录弹窗（摘要条 + 标签页），在当前页的记录内上一条 / 下一条。
const detailTab = ref<'overview' | 'tokens'>('overview')
watch(() => selectedId.value !== null, open => { if (open) detailTab.value = 'overview' })
const detailTabs = computed(() => [
  { value: 'overview' as const, label: t('console.portal.detailTabs.overview') },
  { value: 'tokens' as const, label: t('console.portal.detailTabs.tokens') },
])
const position = computed(() => records.value?.items.findIndex(item => item.id === selectedId.value) ?? -1)
function move(offset: number) { const next = records.value?.items[position.value + offset]; if (next) selectedId.value = next.id }
const detailStats = computed(() => selected.value ? [
  { label: t('console.portal.duration'), value: selected.value.latencyMs == null ? null : duration(selected.value.latencyMs) },
  { label: t('console.portal.firstToken'), value: selected.value.firstTokenLatencyMs == null ? null : duration(selected.value.firstTokenLatencyMs) },
  { label: 'Token', value: selected.value.tokenDetails?.totalTokens == null ? null : formatNumber(selected.value.tokenDetails.totalTokens) },
  { label: t('console.portal.cost'), value: cost(selected.value, true) === null ? null : (selected.value.costSource === 'calculated' ? '≈ ' : '') + cost(selected.value, true) },
] : [])
const detailSubtitle = computed(() => selected.value ? [formatDate(selected.value.createdAt), selected.value.model].filter(Boolean).join(' · ') : '')
function cost(record: KeyUsageRecord | KeyUsageRecordSummary, exact = false) { return record.costAmount !== null && record.costCurrency ? formatMoney(record.costAmount, record.costCurrency, exact ? 'exact' : 4) : null }
</script>

<template>
  <div class="kp">
    <header class="kp__top">
      <div class="kp__brand"><BrandLogo :size="28" /><b>{{ BRAND.name }}</b></div>
      <div class="kp__right">
        <UButton size="sm" variant="ghost" :loading="auth.loading" @click="logout"><template #icon><LogOut :size="14" /></template>{{ t('console.auth.logout') }}</UButton><LocaleSwitch />
        <ThemeToggle />
      </div>
    </header>
    <main class="kp__main">
      <div class="kp__title">
        <h1>{{ overview?.key.name ?? t('console.portal.title') }}</h1>
        <StatusText :tone="state?.tone ?? 'neutral'" :title="state?.reason" emphasis>{{ state?.label ?? '—' }}</StatusText><span v-if="state?.recover" class="kp__recover">{{ state.recover }}</span>
        <span class="mono faint kp__prefix">{{ overview?.key.prefix }}••••</span>
        <!-- 接入配置是持有人最常找的操作，用显式按钮而不是藏在打码前缀上 -->
        <UButton :disabled="!overview" @click="configuring = true"><template #icon><PlugZap :size="14" /></template>{{ t('console.portal.configure') }}</UButton>
      </div>

      <UNotice v-if="error || recordsError || logoutError" tone="danger">{{ error || recordsError || logoutError }}</UNotice>
      <UNotice v-if="overview && overview.analytics.state !== 'ready'" tone="warn">{{ t('console.portal.analytics.' + overview.analytics.state) }}</UNotice>
      <!-- 金额限额与调用限制合为一张卡：左侧按结算窗口的限额，右侧并发与 RPM -->
      <UCard :title="t('console.portal.limitsTitle')" :description="t('console.portal.budgetHint')">
        <div class="kp__limitsRow">
          <div class="kp__windows"><div v-for="budget in budgets" :key="budget.label" class="kp__win" :class="{ 'is-out': budget.percent != null && budget.percent >= 100 }">
          <span class="kp__win-label">{{ budget.label }}</span>
          <div class="kp__amount mono">{{ formatUsd(budget.used) }}<span class="kp__of"> / <UUnlimited v-if="budget.percent === null" :size="14" /><template v-else>{{ formatUsd(budget.limit, /[1-9]/.test(budget.limit.split('.')[1] ?? '') ? undefined : 0) }}</template></span></div>
          <UProgress :value="budget.percent" auto />
          <span class="kp__win-foot">{{ budget.percent === null ? t('console.portal.unlimitedBudget') : t('console.portal.remainingBudget', { amount: formatUsd(budget.remaining) }) }} · {{ budget.reset ? t(budget.explicit ? 'console.key.quotaDetails.windowExpires' : 'console.key.resetsAt', { at: formatDate(budget.reset) }) : t('console.key.windowNotOpened') }}</span>
        </div></div>
          <dl class="kp__limits"><div><dt>{{ t('console.key.liveConcurrency') }}</dt><dd class="mono"><UValue :value="overview?.key.liveConcurrency" /> / <UUnlimited v-if="overview?.key.maxConcurrency === 0" :size="13" /><UValue v-else :value="overview?.key.maxConcurrency" /></dd></div><div><dt>{{ t('console.portal.rpm') }}</dt><dd class="mono"><UUnlimited v-if="overview?.key.requestsPerMinute === 0" :size="13" /><template v-else><UValue :value="overview?.key.requestsPerMinute" /> RPM</template></dd></div></dl>
        </div>
      </UCard>

      <UCard :title="t('console.portal.usage')" :description="t('console.portal.ownTrend')">
        <template #actions><USegmented v-model="period" size="sm" :options="periods" :aria-label="t('console.portal.range')" /></template>
        <dl class="kp__kpi">
          <div><dt>{{ t('console.portal.requests') }}</dt><dd class="mono"><USkeleton v-if="loading" width="72px" height="24px" /><UValue v-else :value="overview?.summary.requests" :format="fmtCompact" /></dd></div>
          <div :title="overview?.summary.tokensIncomplete ? t('console.portal.partialTokens') : undefined"><dt>Token</dt><dd class="mono"><USkeleton v-if="loading" width="72px" height="24px" /><UValue v-else :value="overview?.summary.totalTokens" :format="fmtCompact" /></dd></div>
          <div :title="overview?.summary.costIncomplete ? t('console.portal.billingHint') : undefined"><dt>{{ t('console.dashboard.tabs.cost') }}</dt><dd class="mono"><USkeleton v-if="loading" width="72px" height="24px" /><UValue v-else :value="overview ? formatUsd(overview.summary.costUsd) : null" /></dd></div>
          <div :title="t('console.requests.successRule')"><dt>{{ t('common.v47d2ca1352') }}</dt><dd class="mono"><USkeleton v-if="loading" width="72px" height="24px" /><UValue v-else :value="overview?.summary.successRate == null ? null : fmtPercent(overview.summary.successRate * 100)" /></dd></div>
        </dl>
        <UAreaChart :series="[{ name: t('console.dashboard.tabs.requests'), color: 'var(--accent)', values: overview?.trend.map(point => point.requests) ?? [] }, { name: t('console.portal.failedAndInterrupted'), color: 'var(--danger-solid)', values: overview?.trend.map(point => point.failedRequests + point.incompleteRequests) ?? [], fill: false }]" :labels="overview?.trend.map(point => point.label) ?? []" :height="160" />
      </UCard>

      <UCard :title="t('console.portal.records')" :description="t('console.portal.failureHint')" flush class="kp__recent">
        <template #actions><USegmented v-model="kind" size="sm" :options="kinds" :aria-label="t('console.portal.records')" /></template>
        <UTable :columns="columns" :rows="records?.items ?? []" :loading="recordsLoading" @row-click="selectedId = $event.id">
          <template #cell-createdAt="{ row }"><span class="mono">{{ fmtDateTime(Date.parse(row.createdAt)) }}</span></template>
          <template #cell-model="{ row }"><div class="kp__model"><ProviderMark :provider="row.provider ?? 'unknown'" :label="false" /><span class="mono">{{ row.model }}</span></div></template>
          <template #cell-status="{ row }"><div class="kp__res"><StatusText :tone="statusTones[row.status]">{{ t('console.portal.statuses.' + row.status) }}<template v-if="row.status === 'success' && row.latencyMs != null"> · {{ fmtMs(row.latencyMs) }}</template></StatusText><span v-if="row.failureReason" class="kp__why" :title="t('console.portal.failureReasons.' + row.failureReason)">{{ t('console.portal.failureReasons.' + row.failureReason) }}</span></div></template>
          <template #cell-cost="{ row }"><UValue :value="cost(row)" :title="cost(row, true) ?? undefined" :unknown-hint="t('console.portal.billingHint')" /></template>
          <template #cell-tokens="{ row }"><UValue :value="row.totalTokens" :format="fmtCompact" /></template>
          <template #empty><UEmpty :title="t('common.v8789aaa26c')" /></template>
        </UTable>
        <UPagination v-if="(records?.total ?? 0) > 12" v-model:page="page" :page-size="12" :sizes="[12]" :total="records?.total ?? 0" :disabled="recordsLoading" />
      </UCard>
    </main>
    <KeyUseDialog :self="configuring && overview ? overview.key : null" @close="configuring = false" />
    <RecordDialog :open="!!selectedId" :title="selected?.id ?? selectedId ?? ''" :subtitle="detailSubtitle" :index="Math.max(position, 0)" :total="records?.items.length ?? 0" :busy="detailLoading" @close="selectedId = null" @prev="move(-1)" @next="move(1)">
      <template #status><StatusText v-if="selected" :tone="statusTones[selected.status]">{{ t('console.portal.statuses.' + selected.status) }}<template v-if="selected.statusCode != null"> · {{ selected.statusCode }}</template></StatusText></template>
      <template #summary><RecordStats v-if="selected" :items="detailStats" /></template>
      <template #tabs><UTabs v-if="selected" v-model="detailTab" :items="detailTabs" /></template>
      <template #main>
        <UNotice v-if="detailError" tone="danger">{{ detailError }} <UButton @click="refreshDetail">{{ t('console.retry') }}</UButton></UNotice>
        <p v-if="detailLoading && !selected" class="faint">{{ t('console.loading') }}</p>
        <template v-if="selected">
          <template v-if="detailTab === 'overview'">
            <UNotice v-if="selected.failureReason" tone="warn">{{ t('console.portal.failureReasons.' + selected.failureReason) }}</UNotice>
            <dl class="kp__dl"><dt>{{ t('console.portal.requestId') }}</dt><dd class="mono">{{ selected.id }}</dd><dt>{{ t('console.portal.route') }}</dt><dd><UValue :value="selected.route" /></dd><dt>{{ t('console.portal.model') }}</dt><dd><UValue :value="selected.model" /></dd><dt>{{ t('console.portal.transport') }}</dt><dd><UValue :value="selected.clientTransport" /> → <UValue :value="selected.upstreamTransport" /></dd><dt>{{ t('console.portal.clientIp') }}</dt><dd><UValue :value="selected.clientIp" /></dd><dt>User-Agent</dt><dd><UValue :value="selected.userAgent" /></dd></dl>
          </template>
          <template v-else>
            <dl class="kp__dl kp__dl--2"><template v-for="field in tokenFields" :key="field"><dt>{{ t('console.portal.tokens.' + field) }}</dt><dd class="mono"><UValue :value="selected.tokenDetails?.[field]" :format="formatNumber" /></dd></template></dl>
            <p class="faint kp__hint">{{ t('console.portal.billingHint') }}</p>
          </template>
        </template>
      </template>
    </RecordDialog>
  </div>
</template>

<style scoped>
.kp { min-height: 100%; display: flex; flex-direction: column; }
.kp__top { display: flex; align-items: center; justify-content: space-between; height: var(--topbar-h); padding: 0 var(--space-5); border-bottom: 1px solid var(--line); background: var(--surface); }
.kp__brand { display: flex; align-items: center; gap: 10px; }
.kp__right { display: flex; align-items: center; gap: var(--space-3); }
.kp__main { width: 100%; max-width: 1120px; margin: 0 auto; padding: var(--space-5); display: grid; gap: var(--space-4); align-content: start; }
.kp__title { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; }
.kp__recover { font-size: var(--text-sm); color: var(--text-2); }
.kp__prefix { margin-left: auto; }
h1 { font-size: var(--text-xl); font-weight: 650; }
.kp__windows { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: var(--space-3); }
.kp__win { display: grid; gap: var(--space-2); padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); }
.kp__win.is-out { background: var(--warn-soft); }
.kp__win-label, .kp__win-foot { font-size: var(--text-sm); color: var(--text-2); }
.kp__win.is-out .kp__win-foot { color: var(--warn); font-weight: 600; }
.kp__amount { font-size: 22px; font-weight: 650; }
.kp__of { font-size: var(--text-md); font-weight: 500; color: var(--text-2); }
/* 限额窗口在左，并发与 RPM 竖排在右；窄屏改为上下堆叠 */
.kp__limitsRow { display: grid; grid-template-columns: minmax(0, 1fr) 200px; gap: var(--space-4); align-items: stretch; }
@media (max-width: 760px) { .kp__limitsRow { grid-template-columns: minmax(0, 1fr); } }
.kp__limits { margin: 0; display: grid; align-content: center; gap: var(--space-4); padding-left: var(--space-4); border-left: 1px solid var(--line); }
.kp__limits div { display: grid; gap: 2px; }
.kp__limits dt { font-size: var(--text-sm); color: var(--text-2); }
.kp__limits dd { margin: 0; font-size: 18px; font-weight: 650; }
.kp__kpi { margin: 0 0 var(--space-4); display: grid; grid-template-columns: repeat(auto-fit, minmax(140px, 1fr)); gap: var(--space-3); }
.kp__kpi div { display: grid; gap: 2px; }
.kp__kpi dt { font-size: var(--text-sm); color: var(--text-2); }
.kp__kpi dd { margin: 0; font-size: 22px; font-weight: 650; }
.kp__model { display: flex; align-items: center; gap: 8px; }
.kp__res { display: grid; gap: 2px; min-width: 0; }
.kp__why { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); color: var(--text-2); }
.kp__back { border: 0; padding: 0; background: none; cursor: pointer; font: inherit; }/* 记录详情键值：标签列固定，值可换行；Token 明细两组并排 */
.kp__dl { display: grid; grid-template-columns: 140px minmax(0, 1fr); gap: 0 var(--space-4); margin: 0; max-width: 720px; font-size: var(--text-sm); }
.kp__dl dt, .kp__dl dd { padding: 8px 0; border-bottom: 1px solid var(--line); }
.kp__dl dt { color: var(--text-3); }
.kp__dl dd { margin: 0; overflow-wrap: anywhere; }
.kp__dl--2 { grid-template-columns: 140px minmax(0, 1fr) 140px minmax(0, 1fr); max-width: none; }
.kp__hint { margin: var(--space-3) 0 0; font-size: var(--text-xs); }

</style>
