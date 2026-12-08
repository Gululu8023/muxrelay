<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { useRouter } from 'vue-router'
import { Ban, Eye, Play, ShieldCheck, ShieldX, TriangleAlert } from '@lucide/vue'
import { UButton, UCard, UField, UNotice, UOverview, UProgress, USelect, UTable, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { evaluateGuard, getGuardRecords, getGuardRecordPage } from '@/api/modules/guard'
import type { GuardAssessment } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatNumber, t } from '@/i18n'
import { actionLabel, actionTone, useGuardState } from './state'
import StatusText from '@/domain/shared/StatusText.vue'
import CardRow from '@/patterns/CardRow.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { fmtRelative, fmtClock } from '@/utils/format'
const emit = defineEmits<{ config: [group?: 'local' | 'review' | 'lock' | 'learning'] }>()
const state = useGuardState(), settings = state.data
const router = useRouter()
function showMissing() {
  const range = data.value?.range
  if (range) void router.replace({ path: '/guard', query: { tab: 'records', action: 'missing', start: range.start, end: range.end } })
}
const { data, loading, error } = useRemoteData(async signal => {
  // 所有卡片共用同一平台范围和请求时间锚点，图表不从最近几条记录推算。
  const query = state.query.value, options = { signal, silent: true }
  const [summary, recent] = await Promise.all([
    getGuardRecords({ ...query, page: 1, pageSize: 1, includeCharts: true }, options),
    getGuardRecordPage({ ...query, page: 1, pageSize: 5, action: 'triggered' }, options),
  ])
  return { summary, recent, range: query }
}, { cache: 'guard.overview', key: () => state.query.value.protocol })
const kpis = computed(() => [
  { key: 'total', icon: ShieldCheck, tone: 'accent' as const }, { key: 'blocked', icon: Ban, tone: 'danger' as const },
  { key: 'warned', icon: TriangleAlert, tone: 'warn' as const }, { key: 'observedHits', icon: Eye, tone: 'info' as const },
  { key: 'upstreamRejected', icon: ShieldX, tone: 'neutral' as const },
].map(item => ({ ...item, label: t('console.guard.metrics.' + item.key), value: data.value ? formatNumber(data.value.summary.summary[item.key as 'total' | 'blocked' | 'warned' | 'observedHits' | 'upstreamRejected']) : '—', hint: t('console.guard.last24Hours') })))
const status = computed(() => {
  const config = settings.value?.config
  if (!config) return []
  return [
    { key: 'local' as const, label: t('console.guard.groups.local'), value: !config.enabled ? t('console.guard.v6744b4c6a9') : t('console.guard.mode.' + config.mode), detail: t('console.guard.fields.threshold') + ' ' + config.threshold + ' · ' + (config.strictTerminalEnabled ? t('console.guard.va5d9b148b7') + config.strictThreshold : t('console.guard.v02d64268ef')), off: !config.enabled },
    { key: 'review' as const, label: t('console.guard.groups.review'), value: config.reviewEnabled ? config.scope === 'all' ? t('console.guard.scope.all') : t('console.guard.scope.local_candidates') : t('console.guard.v6744b4c6a9'), detail: config.reviewEnabled ? (config.reviewRequestMode === 'chat_completions' ? 'Chat Completions' : 'Moderations') + ' · ' + config.reviewModel : t('console.guard.va63c8b459b'), off: !config.reviewEnabled },
    { key: 'lock' as const, label: t('console.guard.groups.lock'), value: t(config.conversationLockEnabled ? 'console.enabled' : 'console.disabled'), detail: config.conversationLockEnabled ? t('console.guard.lockHours', { hours: config.conversationLockTtlHours }) : t('console.guard.vb9314a8f11'), off: !config.conversationLockEnabled },
    { key: 'learning' as const, label: t('console.guard.groups.learning'), value: t(config.learningEnabled ? 'console.enabled' : 'console.disabled'), detail: t('console.guard.vc3648a9001'), off: !config.learningEnabled },
  ]
})
const hourly = computed(() => {
  const buckets = (data.value?.summary.hourly ?? []).map(item => ({ hour: fmtClock(Date.parse(item.start)).slice(0, 2), block: item.blocked, warn: item.warned, allow: item.allowed }))
  return { buckets, max: Math.max(1, ...buckets.map(item => item.block + item.warn + item.allow)) }
})
const categories = computed(() => {
  const rows = data.value?.summary.categories ?? []
  const max = Math.max(1, ...rows.map(item => item.count))
  return rows.map(item => ({ name: item.category, n: item.count, pct: item.count / max * 100 }))
})
const recent = computed(() => data.value?.recent.items.map(row => ({ ...row, id: row.requestId })) ?? [])
const recentCols = computed<TableColumn[]>(() => [
  { key: 'startedAt', label: t('console.requests.columns.time'), width: '110px', kind: 'time' },
  { key: 'key', label: t('console.requests.dimensions.apiKey'), width: '18%' },
  { key: 'protocol', label: t('console.guard.v635146483b') },
  { key: 'category', label: t('console.guard.ruleFields.category'), width: '16%' },
  { key: 'action', label: t('console.guard.recentColumns.action'), width: '150px' },
])
const sample = ref(''), origin = ref('current_user'), result = ref<GuardAssessment | null>(null), evaluating = ref(false), evaluationError = ref('')
let controller: AbortController | undefined
// 结论属于提交时的样例和规则；编辑输入或刷新规则后不再展示旧结论。
watch([sample, origin, state.asOf], () => { controller?.abort(); result.value = null; evaluating.value = false; evaluationError.value = '' })
onScopeDispose(() => { controller?.abort(); sample.value = ''; result.value = null })
async function run() {
  if (evaluating.value) return
  if (!sample.value || new TextEncoder().encode(sample.value).length > 262144) { evaluationError.value = t('console.guard.sampleLimit'); return }
  controller?.abort(); controller = new AbortController(); const signal = controller.signal
  evaluating.value = true; evaluationError.value = ''; result.value = null
  try {
    // 服务端执行生产本地规则；试运行不保存样例，不调用外部复审，也不伪造关键词评分。
    const value = await evaluateGuard({ text: sample.value, origin: origin.value }, { signal, silent: true })
    if (!signal.aborted) result.value = value
  } catch (cause) { if (!signal.aborted) evaluationError.value = operationError(cause) }
  finally { if (!signal.aborted) evaluating.value = false }
}
</script>
<template>
  <div class="go">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <!-- 结果未知 = 请求没有落下审查摘要（覆盖缺口，正常应接近 0）。附在审查总数旁作为可点击的补充说明，
         与总数一起读；不用全宽告警条，避免没有直接可做的操作却占据页面首屏 -->
    <UOverview :items="kpis">
      <template #hint="{ item }">
        {{ item.hint }}
        <button v-if="item.key === 'total' && data?.summary.summary.missing" type="button" class="go__missing" @click="showMissing">{{ t('console.guard.missingCount', { count: formatNumber(data.summary.summary.missing) }) }}</button>
      </template>
    </UOverview>

    <CardRow cap cols="repeat(2, minmax(0, 1fr))">
      <UCard :title="t('console.guard.protection')" :description="t('console.guard.vca1a6d7932')">
        <div class="go__st">
          <button v-for="s in status" :key="s.key" type="button" :class="{ 'is-off': s.off }" @click="emit('config', s.key)">
            <span class="faint">{{ s.label }}</span><b>{{ s.value }}</b><span class="faint">{{ s.detail }}</span>
          </button>
        </div>
      </UCard>

      <UCard :title="t('console.guard.v10a2795012')" :description="t('console.guard.v1ce7d54572')">
        <template #actions><UButton variant="primary" size="sm" :disabled="!sample.trim() || evaluating" @click="run" :loading="evaluating"><template #icon><Play :size="13" /></template>{{ t('console.guard.run') }}</UButton></template>
        <UField :label="t('console.guard.originLabel')" width="sm"><USelect v-model="origin" :aria-label="t('console.guard.originLabel')" :options="[{ label: t('console.guard.origin.current_user'), value: 'current_user' }, { label: t('console.guard.origin.system'), value: 'system' }, { label: t('console.guard.origin.history'), value: 'history' }, { label: t('console.guard.origin.tool_output'), value: 'tool_output' }]" /></UField>
        <UField :label="t('console.guard.v570ea553d3')" class="go__f" :hint="t('console.guard.vb0f0cb67c3')"><textarea v-model="sample" rows="4" maxlength="262144" class="mono go__area" :aria-label="t('console.guard.v570ea553d3')" /></UField>
        <UNotice v-if="evaluationError" tone="danger">{{ evaluationError }}</UNotice>
        <div v-if="result" class="go__res">
          <div class="go__rh"><StatusText :tone="actionTone[result.action]">{{ actionLabel(result.action) }}</StatusText><span v-if="result.mode === 'observe' && result.wouldAction !== 'allow'" class="faint">{{ t('console.guard.veaad0dfcd1') }}{{ actionLabel(result.wouldAction) }}</span><span class="mono">{{ t('console.guard.v2488930c4f') }} {{ result.decisionScore }}</span><span class="faint">{{ t('console.guard.v4ce4c98eb2') }} {{ t('console.guard.coverage.' + result.coverage) }}</span></div>
          <p v-if="!result.hits.length" class="faint">{{ t('console.guard.vafdf9f6481') }}</p>
          <ul v-else><li v-for="h in result.hits" :key="h.ruleId"><b>{{ h.ruleId }}</b><span class="mono faint">{{ h.category }}</span><span class="mono">{{ t('console.guard.ruleFields.weight') }} {{ h.effectiveWeight }}</span></li></ul>
        </div>
      </UCard>
    </CardRow>

    <CardRow cap cols="repeat(2, minmax(0, 1fr))">
      <UCard :title="t('console.guard.categories')" :description="t('console.guard.v4de355ed0a')">
        <p v-if="!categories.length" class="faint">{{ t('console.guard.noHits') }}</p>
        <ul v-else class="go__cats">
          <li v-for="c in categories" :key="c.name"><span class="mono">{{ c.name }}</span><UProgress :value="c.pct" /><b class="num">{{ c.n }}</b></li>
        </ul>
      </UCard>
      <UCard :title="t('console.guard.hourly')" :description="t('console.guard.vfb63809438')">
        <div class="go__bars" role="img" :aria-label="t('console.guard.v84c13753a7')">
          <div v-for="(b, i) in hourly.buckets" :key="i" class="go__bar" :title="t('console.guard.v77764a60e3', { value0: b.hour, value1: b.block, value2: b.warn, value3: b.allow })">
            <i class="is-allow" :style="{ height: `${(b.allow / hourly.max) * 100}%` }" /><i class="is-warn" :style="{ height: `${(b.warn / hourly.max) * 100}%` }" /><i class="is-block" :style="{ height: `${(b.block / hourly.max) * 100}%` }" />
          </div>
        </div>
        <div class="go__legend faint"><span><i class="is-block" />{{ t('console.guard.profileColumns.blocked') }}</span><span><i class="is-warn" />{{ t('console.guard.profileColumns.warned') }}</span><span><i class="is-allow" />{{ t('console.guard.bucket.allowed') }}</span></div>
      </UCard>
    </CardRow>

    <UCard :title="t('console.guard.recent')" :description="t('console.guard.va92116f8d0')" flush>
      <UTable :columns="recentCols" :rows="recent" :loading="loading" :interactive="false">
        <template #cell-startedAt="{ row }"><span class="faint">{{ fmtRelative(Date.parse(row.startedAt)) }}</span></template>
        <template #cell-key="{ row }">{{ row.clientKeyName ?? row.clientKeyId }}</template>
        <template #cell-protocol="{ row }"><div class="go__m"><ProviderMark :provider="row.protocol ?? 'unknown'" :label="false" /><span class="mono">{{ row.model }}</span></div></template>
        <template #cell-category="{ row }"><UValue :value="row.assessment?.categoryNames.join(', ') ?? null" :unknown-hint="t('console.guard.v692bf9768a')" /></template>
        <template #cell-action="{ row }"><StatusText :tone="actionTone[row.assessment?.action ?? 'missing']">{{ actionLabel(row.assessment?.action) }}</StatusText><span v-if="row.assessment?.mode === 'observe' && row.assessment.wouldAction !== 'allow'" class="faint go__w">{{ t('console.guard.v0c544fef08') }}{{ actionLabel(row.assessment?.wouldAction) }}</span></template>
      </UTable>
    </UCard>
    <p class="faint go__ms">{{ t('console.guard.v654955ab03') }} {{ data?.summary.summary.averageLocalMs == null ? '—' : formatNumber(data.summary.summary.averageLocalMs) + ' ms' }}</p>
  </div>
</template>

<style scoped>
.go { display: grid; gap: var(--space-4); align-content: start; }
.go__missing { margin-left: auto; padding: 0; border: 0; background: none; font: inherit; color: var(--warn); text-decoration: underline dotted; text-underline-offset: 3px; cursor: pointer; }
.go__bars { display: flex; align-items: flex-end; gap: 3px; height: 110px; }
.go__bar { flex: 1; height: 100%; border-bottom: 2px solid var(--line); display: flex; flex-direction: column-reverse; justify-content: flex-start; }
.go__bar i, .go__legend i { display: block; }
.go__bar i.is-allow, .go__legend i.is-allow { background: var(--ok-solid); opacity: 0.55; }
.go__bar i.is-warn, .go__legend i.is-warn { background: var(--warn-solid); }
.go__bar i.is-block, .go__legend i.is-block { background: var(--danger-solid); }
.go__legend { display: flex; gap: var(--space-4); margin-top: var(--space-3); font-size: var(--text-xs); }
.go__legend span { display: inline-flex; align-items: center; gap: 6px; }
.go__legend i { width: 8px; height: 8px; border-radius: 2px; }
.go__st { display: grid; grid-template-columns: 1fr 1fr; gap: var(--space-2); }
.go__st button { display: grid; gap: 2px; padding: var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); text-align: left; cursor: pointer; color: var(--text); }
.go__st button:hover { border-color: var(--accent); }
.go__st button.is-off b { color: var(--text-3); }
.go__st .faint { font-size: var(--text-xs); }
.go__cats { margin: 0; padding: 0; list-style: none; display: grid; gap: var(--space-2); }
.go__cats li { display: grid; grid-template-columns: 140px 1fr 32px; align-items: center; gap: var(--space-3); font-size: var(--text-sm); }
.go__cats b { text-align: right; }
.go__f { margin-top: var(--space-3); }
.go__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-xs); resize: vertical; }
.go__res { margin-top: var(--space-3); padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); display: grid; gap: var(--space-2); font-size: var(--text-sm); }
.go__rh { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; }
.go__res ul { margin: 0; padding: 0; list-style: none; }
.go__res li { display: flex; gap: var(--space-3); align-items: center; padding: 4px 0; }
.go__res li .mono:last-child { margin-left: auto; }
.go__m { display: flex; align-items: center; gap: 8px; }
.go__w { margin-left: 8px; font-size: var(--text-xs); }
.go__ms { font-size: var(--fs-hint); }
</style>
