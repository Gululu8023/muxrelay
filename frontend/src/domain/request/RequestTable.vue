<script setup lang="ts">
import { Brain, CornerDownRight, RotateCw, Shrink, Zap } from '@lucide/vue'
import { UEmpty, UPopover, UTable, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import type { UsageListRecord } from '@/api/modules/usage'
import { formatMoney, formatNumber, t } from '@/i18n'
import { fmtCompact, fmtDateTime, fmtMs, fmtPercent } from '@/utils/format'
import PlatformCell from '@/domain/shared/PlatformCell.vue'
import PlanTag from '@/domain/shared/PlanTag.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import RequestCostDetails from './RequestCostDetails.vue'
import RequestLatencyDetails from './RequestLatencyDetails.vue'
import { accountPoolFailure, accountPoolHint, cacheRate as recordedCacheRate, count, milliseconds, outcomeLabel, requestAccountLabel } from './requestColumns'
const props = withDefaults(defineProps<{ columns: TableColumn[], rows: UsageListRecord[], loading?: boolean, sortKey?: string | null, sortDir?: 'asc' | 'desc' }>(), { sortKey: null, sortDir: 'desc' })
const emit = defineEmits<{ rowClick: [row: UsageListRecord], sort: [key: string] }>()
type Transport = 'sse' | 'ws' | 'http' | 'unknown'
const TRANSPORT: Record<Transport, string> = { sse: 'SSE', ws: 'WS', http: 'HTTP', unknown: '—' }
const TRANSPORT_TINT: Record<Transport, string> = { sse: 'tint-cyan', ws: 'tint-purple', http: '', unknown: '' }
const EFFORT_TINT: Record<string, string> = { minimal: 'tint-cyan', low: 'tint-cyan', medium: 'tint-blue', high: 'tint-orange', xhigh: 'tint-purple', max: 'tint-purple' }
const transportOf = (value: string | null): Transport => value === 'http_sse' ? 'sse' : value === 'websocket' ? 'ws' : value === 'http_json' ? 'http' : 'unknown'
// 速度档位按平台判断：Anthropic 只看实际 speed（Priority 容量档位不等于 Fast）；OpenAI 看最终发送的 service_tier。
function speedMode(row: UsageListRecord): 'fast' | 'ultrafast' | null {
  if (row.provider === 'anthropic') return row.speed === 'fast' ? 'fast' : null
  const tier = row.serviceTier?.toLowerCase()
  return tier === 'ultrafast' ? 'ultrafast' : tier === 'priority' || tier === 'fast' ? 'fast' : null
}
function extra(row: UsageListRecord) { return {
  outcome: row.logicalOutcome, retries: Math.max(0, row.attemptCount - 1), upstreamModel: row.upstreamModel && row.upstreamModel !== row.requestedModel ? row.upstreamModel : null,
  effort: row.reasoningEffort, reasoning: row.thinkingMode === 'enabled' || row.thinkingMode === 'adaptive', speed: speedMode(row),
  clientTransport: transportOf(row.clientTransport), upstreamTransport: transportOf(row.upstreamTransport), endpoint: row.route,
  clientIp: row.clientIp, userAgent: row.userAgent,
} }
const n = (value: number | null | undefined) => value == null ? '—' : formatNumber(value)
const tokenCompact = (value: number | null | undefined) => value == null ? '—' : fmtCompact(value)
const accountLabel = (row: UsageListRecord) => requestAccountLabel(row, row.authenticationKind === 'oauth')
const failed = (row: UsageListRecord) => row.logicalOutcome === 'failed'
const hasIssue = (row: UsageListRecord) => failed(row) || row.logicalOutcome === 'incomplete'
const status = (row: UsageListRecord) => row.clientStatusCode ?? row.upstreamStatusCode
// 两端都是 WebSocket 时单次请求没有 HTTP 状态，记录保持未知；列表改显示结果文字，不补造状态码。
const statusText = (row: UsageListRecord) => status(row) ?? outcomeLabel(row.logicalOutcome)
const resultTone = (row: UsageListRecord) => hasIssue(row) ? (status(row) ?? 0) >= 500 ? 'danger' : 'warn' : row.logicalOutcome === 'succeeded' ? 'ok' : 'neutral'
const issueTone = (row: UsageListRecord) => (status(row) ?? 0) >= 500 ? 'danger' : 'warn'
const issueOf = (row: UsageListRecord) => ({ source: row.errorOrigin, code: row.errorCode, text: accountPoolHint(row) ?? row.errorMessage ?? t('console.requests.unknownError') })
const retryTitle = (row: UsageListRecord) => t('console.requests.retryOutcome', { count: extra(row).retries, outcome: outcomeLabel(row.logicalOutcome) })
const sourceLabel = (source: string) => t('console.requests.origins.' + source)
const cacheRate = (row: UsageListRecord) => { const rate = recordedCacheRate(row); return rate == null ? null : rate * 100 }
// 显示保留一位小数并向下取整：99.95% 不会显示成 100%，只有全部命中才显示 100%；着色仍按原值判断。
const cacheLabel = (row: UsageListRecord) => { const rate = cacheRate(row); return rate == null ? '—' : fmtPercent(Math.floor(rate * 10) / 10, 1) }
// 命中率着色：≥50% 绿、<15% 橙，单元格与弹层同一规则
const cacheTone = (row: UsageListRecord) => { const rate = cacheRate(row); return rate == null ? '' : rate >= 50 ? 'is-good' : rate < 15 ? 'is-low' : '' }
/**
 * 两家同一结构：账本输入已归一化为含缓存读写的总输入，输出含推理/thinking，子项缩进列在总数下。
 * 所有子项按实际观测展示，不按 Provider 假定已知或隐藏；图片 Token 可能与其他子项重叠，不进入组成条。
 */
const isOpenAI = (row: UsageListRecord) => row.provider === 'openai'
// 只有所属子项完整时才拆分互斥组成，部分已知时保留总数段，明细仍分别显示已知值。
function tokenMix(row: UsageListRecord) {
  const k = row.tokenDetails
  if (k.inputTokens === null || k.outputTokens === null) return []
  const splitInput = k.cachedInputTokens !== null && k.cacheWriteInputTokens !== null
  const splitOutput = k.reasoningOutputTokens !== null
  const parts = [
    { key: 'input', label: t(splitInput ? 'console.requests.v05f47276aa' : 'console.pricing.prices.input'), value: splitInput ? k.inputTokens - k.cachedInputTokens! - k.cacheWriteInputTokens! : k.inputTokens, tone: 'var(--accent)' },
    { key: 'cacheRead', label: t('console.pricing.prices.cacheRead'), value: splitInput ? k.cachedInputTokens! : 0, tone: 'var(--info-solid)' },
    { key: 'cacheWrite', label: t('console.pricing.prices.cacheWrite'), value: splitInput ? k.cacheWriteInputTokens! : 0, tone: 'var(--line-strong)' },
    { key: 'output', label: t('console.pricing.prices.output'), value: splitOutput ? k.outputTokens - k.reasoningOutputTokens! : k.outputTokens, tone: 'var(--warn-solid)' },
    { key: 'reasoning', label: isOpenAI(row) ? t('console.requests.v132411ba41') : 'thinking', value: splitOutput ? k.reasoningOutputTokens! : 0, tone: 'var(--text-3)' },
  ]
  const sum = parts.reduce((acc, part) => acc + part.value, 0)
  if (sum <= 0 || parts.some(part => part.value < 0)) return []
  return parts.filter(part => part.value > 0).map(part => ({ ...part, pct: part.value / sum * 100 }))
}
function latencyTone(value: number | null | undefined, kind: 'ttft' | 'total') { if (value == null) return null; const [a,b,c] = kind === 'ttft' ? [1500,4000,8000] : [15000,35000,60000]; return value < a! ? 'good' : value < b! ? 'warn' : value < c! ? 'slow' : 'critical' }
const fmtNullableMs = (value: number | null | undefined) => value == null ? '—' : fmtMs(value)
const highCost = (row: UsageListRecord) => row.aboveCostP95 === true
</script>

<template>
  <UTable
    :columns="columns" :rows="rows" :loading="loading" :sort-key="sortKey" :sort-dir="sortDir" row-height="56px"
    @row-click="r => emit('rowClick', r)" @sort="k => emit('sort', k)"
  >
    <template #cell-time="{ row }"><span class="mono muted">{{ fmtDateTime(Date.parse(row.createdAt)) }}</span></template>

    <template #cell-result="{ row }">
      <span class="rt__result">
        <StatusText v-if="extra(row).outcome === 'cancelled'" tone="neutral" :title="t('console.requests.vb1908da9c7')">{{ t('console.dashboard.trendFields.cancelledRequests') }}</StatusText>
        <UPopover v-else-if="hasIssue(row)">
          <template #trigger>
            <StatusText :tone="failed(row) ? resultTone(row) : 'warn'" emphasis class="rt__issue-trigger">
              <span v-if="failed(row)" :class="{ mono: status(row) != null }">{{ statusText(row) }}</span><template v-else>{{ t('console.requests.vf9d19345a0') }}</template>
            </StatusText>
          </template>
          <div class="rt__pop">
            <div class="rt__pop-head">
              <span class="rt__source" :class="`is-${issueTone(row)}`">{{ sourceLabel(issueOf(row).source) }}</span>
              <span class="mono rt__code">{{ issueOf(row).code || (status(row) == null ? '—' : 'HTTP ' + status(row)) }}</span>
            </div>
            <p class="rt__pop-text">{{ issueOf(row).text }}</p>
            <p v-if="extra(row).retries" class="rt__pop-meta">{{ retryTitle(row) }}</p>
            <p class="rt__pop-meta">{{ t('console.requests.v98dd9452c4') }}</p>
          </div>
        </UPopover>
        <StatusText v-else :tone="resultTone(row)"><span :class="{ mono: status(row) != null }">{{ statusText(row) }}</span></StatusText>
        <span v-if="extra(row).retries" class="rt__retry" :title="retryTitle(row)">
          <RotateCw :size="11" />{{ extra(row).retries }}
        </span>
      </span>
    </template>

    <template #cell-key="{ row }"><span :title="row.clientApiKeyId">{{ row.clientApiKeyName ?? row.clientApiKeyId ?? '—' }}</span></template>

    <template #cell-account="{ row }">
      <span v-if="accountLabel(row)" class="rt__line">
        <!-- 完整邮箱；列宽不够时末尾截断，保住有区分度的前缀；API Key 账号没有邮箱，显示名称 -->
        <span class="rt__name" :title="accountLabel(row)">{{ accountLabel(row) }}</span>
      </span>
      <span v-else-if="accountPoolFailure(row)" class="faint">{{ t('console.requests.accountPool.unavailableTitle') }}</span>
      <UValue v-else :value="null" :unknown-hint="t('console.requests.history.notRecorded')" />
    </template>

    <!-- 平台与认证方式合为一列：两者关联紧密，需要隐藏时一起隐藏；账号与模型格不再各带图标 -->
    <template #cell-platform="{ row }">
      <PlatformCell v-if="row.provider === 'openai' || row.provider === 'anthropic'" :provider="row.provider" :auth="row.authenticationKind === 'api_key' ? 'apikey' : 'oauth'" />
    </template>

    <template #cell-plan="{ row }">
      <PlanTag v-if="row.accountPlanTypeDisplay" :plan="row.accountPlanTypeDisplay" />
      <!-- API Key 上游没有订阅套餐，用固定的 API 胶囊标明接入方式，不显示为未知 -->
      <PlanTag v-else-if="row.authenticationKind === 'api_key'" plan="API" tint="info" strong />
      <UValue v-else :value="null" :unknown-hint="t('console.requests.vf5506c1d16')" />
    </template>

    <template #cell-model="{ row }">
      <span class="rt__line">
        <span class="mono rt__name">{{ row.requestedModel ?? row.model ?? '—' }}</span>
        <span v-if="extra(row).upstreamModel" class="rt__mapped" :title="t('console.requests.v4d16ab40ce', { value0: extra(row).upstreamModel ?? '' })"><CornerDownRight :size="13" /></span>
        <span v-if="extra(row).effort" class="rt__flag" :class="EFFORT_TINT[extra(row).effort!]" :title="t('common.vc8c14507b2')">{{ extra(row).effort }}</span>
        <!-- 只有取值多档的推理强度用胶囊；思考、速度、压缩是有无类标记，按固定顺序用图标，避免一行多个胶囊 -->
        <span v-if="row.provider === 'anthropic' && extra(row).reasoning" class="rt__mark is-thinking" role="img" :title="t('console.requests.vc426b09b61')" :aria-label="t('console.requests.vc426b09b61')"><Brain :size="14" /></span>
        <span v-if="extra(row).speed === 'fast'" class="rt__mark is-speed" role="img" :title="t('console.requests.v5cb3b3b641')" :aria-label="t('console.requests.v5cb3b3b641')"><Zap :size="14" /></span>
        <span v-else-if="extra(row).speed === 'ultrafast'" class="rt__mark is-speed is-double" role="img" :title="t('console.requests.ultrafastHint')" :aria-label="t('console.requests.ultrafastHint')"><Zap :size="14" /><Zap :size="14" /></span>
        <span v-if="row.compact" class="rt__mark is-compact" role="img" :title="t('console.requests.compactHint')" :aria-label="t('console.requests.compactHint')"><Shrink :size="14" /></span>
      </span>
    </template>

    <template #cell-transport="{ row }">
      <span
        v-if="extra(row).upstreamTransport === extra(row).clientTransport" class="rt__flag"
        :class="TRANSPORT_TINT[extra(row).clientTransport] || 'is-neutral'"
      >{{ TRANSPORT[extra(row).clientTransport] }}</span>
      <span
        v-else class="rt__flag" :class="TRANSPORT_TINT[extra(row).upstreamTransport] || 'is-neutral'"
        :title="t('console.requests.v80fb71a0f1', { value0: TRANSPORT[extra(row).upstreamTransport], value1: TRANSPORT[extra(row).clientTransport] })"
      >{{ TRANSPORT[extra(row).upstreamTransport] }}<span class="rt__arrow">→</span>{{ TRANSPORT[extra(row).clientTransport] }}</span>
    </template>

    <template #cell-tokens="{ row }">
      <UPopover>
        <template #trigger>
          <span class="mono rt__tok"><span class="rt__in">↓{{ tokenCompact(row.tokenDetails.inputTokens) }}</span><span class="rt__out">↑{{ tokenCompact(row.tokenDetails.outputTokens) }}</span></span>
        </template>
        <div class="rt__detail">
          <b class="rt__detail-title">{{ t('console.requests.tokenDetails') }}</b>
          <div v-if="tokenMix(row).length" class="rt__mix" role="img" :aria-label="tokenMix(row).map(part => part.label + ' ' + fmtPercent(part.pct, 0)).join('，')">
            <i v-for="part in tokenMix(row)" :key="part.key" :title="part.label + ' ' + fmtPercent(part.pct, 0)" :style="{ width: part.pct + '%', background: part.tone }" />
          </div>
          <div class="rt__kv"><span>{{ t('console.pricing.prices.input') }}</span><b class="mono">{{ n(row.tokenDetails.inputTokens) }}</b></div>
          <div v-if="row.ordinaryInputTokens != null" class="rt__kv is-sub"><span>{{ t('console.requests.v05f47276aa') }}</span><span class="mono">{{ n(row.ordinaryInputTokens) }}</span></div>
          <div class="rt__kv is-sub"><span>{{ t('console.pricing.prices.cacheRead') }}</span><span class="mono">{{ n(row.tokenDetails.cachedInputTokens) }}</span></div>
          <div class="rt__kv is-sub"><span>{{ t('console.pricing.prices.cacheWrite') }}</span><span class="mono">{{ n(row.tokenDetails.cacheWriteInputTokens) }}</span></div>
          <div v-for="bucket in row.cacheWriteDetails" :key="bucket.ttlSeconds" class="rt__kv is-sub"><span>{{ t('console.requests.cacheWriteTtl', { seconds: bucket.ttlSeconds }) }}</span><span class="mono">{{ n(bucket.inputTokens) }}</span></div>
          <div v-if="row.tokenDetails.imageInputTokens != null" class="rt__kv is-sub"><span>{{ t('console.requests.tokens.imageInputTokens') }}</span><span class="mono">{{ n(row.tokenDetails.imageInputTokens) }}</span></div>
          <div class="rt__kv"><span>{{ t('console.pricing.prices.output') }}</span><b class="mono">{{ n(row.tokenDetails.outputTokens) }}</b></div>
          <div class="rt__kv is-sub"><span>{{ isOpenAI(row) ? t('console.requests.v132411ba41') : 'thinking' }}</span><span class="mono">{{ n(row.tokenDetails.reasoningOutputTokens) }}</span></div>
          <div v-if="row.tokenDetails.imageOutputTokens != null" class="rt__kv is-sub"><span>{{ t('console.requests.tokens.imageOutputTokens') }}</span><span class="mono">{{ n(row.tokenDetails.imageOutputTokens) }}</span></div>
          <div class="rt__kv is-total"><span>{{ t('console.requests.billingFields.totalAmountDisplay') }}</span><b class="mono">{{ n(row.tokenDetails.totalTokens) }}</b></div>
        </div>
      </UPopover>
    </template>

    <!-- 与 Token 明细同一弹层样式：比例条长度即命中率（缓存读取 ÷ 含缓存的总输入，两家口径一致），子项缩进列在输入下 -->
    <template #cell-cacheHitRate="{ row }">
      <UPopover>
        <template #trigger><span class="num" :class="cacheTone(row)">{{ cacheLabel(row) }}</span></template>
        <div class="rt__detail">
          <b class="rt__detail-title">{{ t('console.requests.cacheDetails') }}</b>
          <div v-if="cacheRate(row) != null" class="rt__mix" role="img" :aria-label="t('console.requests.columns.cacheHitRate') + ' ' + cacheLabel(row)"><i :style="{ width: cacheRate(row) + '%', background: 'var(--info-solid)' }" /></div>
          <div class="rt__kv"><span>{{ t('console.requests.columns.cacheHitRate') }}</span><b class="num" :class="cacheTone(row)">{{ cacheLabel(row) }}</b></div>
          <div class="rt__kv"><span>{{ t('console.pricing.prices.input') }}</span><b class="mono">{{ n(row.tokenDetails.inputTokens) }}</b></div>
          <div v-if="row.ordinaryInputTokens != null" class="rt__kv is-sub"><span>{{ t('console.requests.v05f47276aa') }}</span><span class="mono">{{ n(row.ordinaryInputTokens) }}</span></div>
          <div class="rt__kv is-sub"><span>{{ t('console.pricing.prices.cacheRead') }}</span><span class="mono">{{ n(row.tokenDetails.cachedInputTokens) }}</span></div>
          <div class="rt__kv is-sub"><span>{{ t('console.pricing.prices.cacheWrite') }}</span><span class="mono">{{ n(row.tokenDetails.cacheWriteInputTokens) }}</span></div>
          <div v-for="bucket in row.cacheWriteDetails" :key="bucket.ttlSeconds" class="rt__kv is-sub"><span>{{ t('console.requests.cacheWriteTtl', { seconds: bucket.ttlSeconds }) }}</span><span class="mono">{{ n(bucket.inputTokens) }}</span></div>
        </div>
      </UPopover>
    </template>

    <template #cell-latency="{ row }">
      <UPopover :hover-delay="200" wide>
        <template #trigger>
          <span class="rt__lat">
            <span><i>{{ t('console.requests.columns.firstText') }}</i><b :class="`lt-${latencyTone(row.latencyDetails.firstTextMs, 'ttft')}`">{{ row.latencyDetails.firstTextMs == null ? '—' : fmtNullableMs(row.latencyDetails.firstTextMs) }}</b></span>
            <span><i>{{ t('console.requests.metrics.latency') }}</i><b :class="`lt-${latencyTone(row.latencyMs, 'total')}`">{{ fmtNullableMs(row.latencyMs) }}</b></span>
          </span>
        </template>
        <RequestLatencyDetails :row="row" />
      </UPopover>
    </template>

    <template #cell-firstToken="{ row }">{{ milliseconds(row.firstTokenLatencyMs) }}</template>
    <template #cell-firstText="{ row }">{{ milliseconds(row.latencyDetails.firstTextMs) }}</template>
    <template #cell-attempts="{ row }">{{ count(row.attemptCount) }}</template>
    <template #cell-cost="{ row }">
      <UPopover :hover-delay="200" wide>
        <template #trigger><b class="num rt__cost" :class="{ 'is-high': highCost(row) }" :title="row.costCurrency ? formatMoney(row.costAmount, row.costCurrency, 'exact') + (highCost(row) ? ' · ' + t('console.requests.aboveP95') : '') : undefined">{{ row.costAmount === null || !row.costCurrency ? '—' : formatMoney(row.costAmount, row.costCurrency, 'request') }}</b></template>
        <RequestCostDetails :row="row" />
      </UPopover>
    </template>

    <template #cell-endpoint="{ row }"><span class="mono">{{ extra(row).endpoint }}</span></template>
    <template #cell-ip="{ row }"><span class="mono muted">{{ extra(row).clientIp }}</span></template>
    <template #cell-ua="{ row }"><span class="mono muted" :title="extra(row).userAgent ?? undefined">{{ extra(row).userAgent }}</span></template>
    <template #cell-id="{ row }"><span class="mono muted">{{ row.id }}</span></template>

    <template #cell-error="{ row }">
      <span v-if="hasIssue(row)" class="rt__issue">
        <span class="rt__source" :class="`is-${issueTone(row)}`">{{ sourceLabel(issueOf(row).source) }}</span>
        <span v-if="issueOf(row).code" class="mono rt__code">{{ issueOf(row).code }}</span>
        <span class="rt__text">{{ issueOf(row).text }}</span>
      </span>
    </template>

    <template #empty><slot name="empty"><UEmpty :title="t('console.requests.empty')" :hint="t('console.requests.emptyHint')" /></slot></template>
  </UTable>
</template>

<style scoped>
.rt__result, .rt__line { display: inline-flex; align-items: center; gap: 8px; max-width: 100%; min-width: 0; }
.rt__name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.rt__retry { display: inline-flex; align-items: center; gap: 2px; color: var(--text-3); font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
.rt__mapped { display: inline-flex; color: var(--info); cursor: pointer; }
/* 有无类标记：图标按语义着色，Ultrafast 用两枚闪电重叠表示 */
.rt__mark { display: inline-flex; flex: none; align-items: center; cursor: default; }
.rt__mark.is-thinking { color: var(--info); }
.rt__mark.is-speed { color: var(--warn); }
.rt__mark.is-double > svg + svg { margin-left: -7px; }
.rt__mark.is-compact { color: var(--text-3); }
.rt__flag { display: inline-flex; align-items: center; height: 20px; padding: 0 8px; border-radius: var(--radius-pill); font-family: var(--font-mono); font-size: var(--text-xs); font-weight: 600; background: var(--tint-bg); color: var(--tint-fg); }
.rt__arrow { margin: 0 3px; color: var(--text-3); }
.rt__tok { display: inline-flex; gap: 8px; cursor: pointer; }
.rt__in { color: var(--ok); }
.rt__out { color: var(--info); }
.rt__flag.is-neutral { background: var(--surface-2); color: var(--text-2); }
.num.is-good { color: var(--ok); }
.num.is-low { color: var(--warn); }
/* 延迟四档，与业务 UI 一致：慢档混入错误色，与警告档区分 */
.lt-good { color: var(--ok); }
.lt-warn { color: var(--warn); }
.lt-slow { color: color-mix(in oklab, var(--warn) 60%, var(--danger)); }
.lt-critical { color: var(--danger); }
.rt__cost { font-weight: 650; color: var(--text); cursor: pointer; }
.rt__cost.is-high { color: var(--warn); }
.rt__lat { display: inline-grid; justify-items: end; gap: 2px; line-height: 1.3; cursor: pointer; font-variant-numeric: tabular-nums; }
.rt__lat > span { display: inline-flex; gap: 6px; align-items: baseline; }
.rt__lat i { font-style: normal; font-size: var(--text-xs); color: var(--text-3); }
.rt__lat b { font-weight: 600; }
.rt__sec { display: flex; justify-content: space-between; margin-top: 6px; padding-top: 6px; border-top: 1px solid var(--line); font-weight: 600; color: var(--text); }
.rt__sec em { font-style: normal; font-size: var(--text-xs); font-weight: 500; color: var(--text-3); }
.rt__detail { display: grid; gap: 6px; min-width: 240px; font-size: var(--text-sm); user-select: text; }
.rt__detail-title { margin-bottom: 2px; }
.rt__mix { display: flex; height: 6px; margin-bottom: 4px; overflow: hidden; border-radius: var(--radius-pill); background: var(--progress-track); }
.rt__kv { display: flex; justify-content: space-between; gap: 16px; color: var(--text-2); }
.rt__kv b { color: var(--text); font-weight: 600; }
.rt__kv.is-sub { padding-left: 12px; font-size: var(--text-xs); color: var(--text-3); }
.rt__kv.is-total { padding-top: 6px; border-top: 1px solid var(--line); color: var(--text); }
.rt__grid { display: grid; grid-template-columns: auto auto auto auto; gap: 4px 14px; font-size: var(--text-xs); }
.rt__grid > span:not(:nth-child(4n + 1)) { text-align: right; }
.rt__unpriced { color: var(--warn); font-size: var(--text-xs); font-weight: 600; cursor: pointer; }
/* 有错误详情的结果加虚线下划线，提示可悬停 */
.rt__issue-trigger { text-decoration: underline dotted; text-underline-offset: 3px; }
.rt__issue { display: flex; align-items: center; gap: 8px; min-width: 0; font-size: var(--text-xs); }
.rt__source { flex: none; padding: 1px 7px; border-radius: var(--radius-sm); font-size: var(--text-xs); font-weight: 600; }
.rt__source.is-warn { background: var(--warn-soft); color: var(--warn); }
.rt__source.is-danger { background: var(--danger-soft); color: var(--danger); }
.rt__code { flex: none; color: var(--text); font-weight: 600; }
.rt__text { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); }
.rt__pop { display: grid; gap: 6px; user-select: text; }
.rt__pop-head { display: flex; align-items: center; gap: 8px; }
.rt__pop-text { margin: 0; color: var(--text); line-height: 1.5; word-break: break-word; }
.rt__pop-meta { margin: 0; color: var(--text-3); font-size: var(--text-xs); }
.u-unknown { color: var(--text-3); cursor: pointer; }
</style>
