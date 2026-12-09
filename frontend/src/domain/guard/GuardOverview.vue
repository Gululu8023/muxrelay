<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Ban, Eye, ShieldCheck, ShieldX, TriangleAlert } from '@lucide/vue'
import { UButton, UCard, UNotice, UOverview, UProgress, UTable, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardRecords, getGuardRecordPage, getGuardLocks, getGuardProfiles } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, t } from '@/i18n'
import { actionLabel, actionTone, useGuardState, guardCategoryLabel, restrictionPaused } from './state'
import StatusText from '@/domain/shared/StatusText.vue'
import CardRow from '@/patterns/CardRow.vue'
import GuardRecordDialog from './GuardRecordDialog.vue'
import AttentionBar from '@/domain/dashboard/AttentionBar.vue'
import type { AttentionItem } from '@/domain/dashboard/AttentionBar.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { fmtRelative, fmtClock } from '@/utils/format'
const emit = defineEmits<{ config: [group?: 'local' | 'review' | 'lock' | 'learning'] }>()
const state = useGuardState(), settings = state.data
const router = useRouter()
// 概览上的入口都是下钻：push 进入列表，浏览器后退回到概览。
function showPending() { void router.push({ path: '/guard', query: { tab: 'events', processingStatus: 'pending' } }) }
function showRestrictions() { void router.push({ path: '/guard', query: { tab: 'events', restriction: 'active' } }) }
function showTriggered() { void router.push({ path: '/guard', query: { tab: 'records', action: 'triggered', start: data.value?.range.start, end: data.value?.range.end } }) }
function showKey(key: string, action?: string) { void router.push({ path: '/guard', query: { tab: 'records', clientKeyId: key, action } }) }
function showProfile(key: string, protocol: string, action?: string) { if (data.value) void router.push({ path: '/guard', query: { tab: 'records', clientKeyId: key, protocol, action, ...data.value.profileRange } }) }
const { data, loading, error } = useRemoteData(async signal => {
  // 所有卡片共用同一平台范围和请求时间锚点，图表不从最近几条记录推算。
  const query = state.query.value, options = { signal, silent: true }
  const [summary, recent, pending, locks, profiles] = await Promise.all([
    getGuardRecords({ ...query, page: 1, pageSize: 1, includeCharts: true }, options),
    getGuardRecordPage({ ...query, page: 1, pageSize: 5, action: 'triggered' }, options),
    getGuardRecordPage({ ...query, page: 1, pageSize: 1, eventsOnly: true, processingStatus: 'pending' }, options),
    getGuardLocks({ page: 1, pageSize: 1, protocol: query.protocol }, options),
    // 密钥统计固定展示风险最高的前 10 个，概览只负责发现问题，不分页。
    getGuardProfiles({ page: 1, pageSize: 10, protocol: query.protocol }, options),
  ])
  // 数字下钻沿用服务端统计快照的 30 天窗口；Key 名链接仍只限定 Key，不修改全局平台范围。
  const profileRange = { start: new Date(Date.parse(profiles.observedAt) - profiles.windowDays * 86400000).toISOString(), end: profiles.observedAt }
  return { summary, recent, pending: pending.total, restrictions: locks.total, profiles: profiles.items, range: query, profileRange }
}, { cache: 'guard.overview', key: () => state.query.value.protocol })
// 审查健康与仪表盘“需要处理”同一形式：只在有异常时出现，每项是带筛选的下钻链接（RouterLink 默认 push）。
const health = computed<AttentionItem[]>(() => {
  const summary = data.value?.summary.summary
  if (!summary) return []
  const to = (action: string) => ({ path: '/guard', query: { tab: 'records', action, start: data.value?.range.start, end: data.value?.range.end } })
  return [
    { key: 'unavailable', label: t('console.guard.health.items.unavailable'), count: summary.unavailable, tone: 'danger' as const, to: to('unavailable') },
    { key: 'coverage', label: t('console.guard.health.items.coverage'), count: summary.coverageError, tone: 'warn' as const, to: to('coverage_error') },
    { key: 'review', label: t('console.guard.health.items.review'), count: summary.reviewFailures, tone: 'warn' as const, to: to('review_failure') },
    { key: 'missing', label: t('console.guard.health.items.missing'), count: summary.missing, tone: 'info' as const, to: to('missing') },
  ].filter(item => item.count > 0)
})
const kpis = computed(() => [
  { key: 'total', icon: ShieldCheck, tone: 'accent' as const }, { key: 'blocked', icon: Ban, tone: 'danger' as const },
  { key: 'warned', icon: TriangleAlert, tone: 'warn' as const }, { key: 'observedHits', icon: Eye, tone: 'info' as const },
  // 上游拒绝意味着本地未拦住且累积账号风险，与拦截同属“请求被拒绝”，用 danger；灰色易被误读为停用。
  { key: 'upstreamRejected', icon: ShieldX, tone: 'danger' as const },
].map(item => ({ ...item, label: t('console.guard.metrics.' + item.key), value: data.value ? formatNumber(data.value.summary.summary[item.key as 'total' | 'blocked' | 'warned' | 'observedHits' | 'upstreamRejected']) : '—', hint: t('console.guard.last24Hours') })))
const status = computed(() => {
  const config = settings.value?.config
  if (!config) return []
  return [
    { key: 'local' as const, label: t('console.guard.groups.local'), value: !config.enabled ? t('console.guard.v6744b4c6a9') : t('console.guard.mode.' + config.mode), detail: t('console.guard.fields.threshold') + ' ' + config.threshold + ' · ' + (config.strictTerminalEnabled ? t('console.guard.va5d9b148b7') + config.strictThreshold : t('console.guard.v02d64268ef')), tone: !config.enabled ? 'danger' as const : config.mode === 'observe' ? 'warn' as const : 'ok' as const },
    { key: 'review' as const, label: t('console.guard.groups.review'), value: config.reviewEnabled ? config.scope === 'all' ? t('console.guard.scope.all') : t('console.guard.scope.local_candidates') : t('console.guard.v6744b4c6a9'), detail: config.reviewEnabled ? (config.reviewRequestMode === 'chat_completions' ? 'Chat Completions' : 'Moderations') + ' · ' + config.reviewModel : t('console.guard.va63c8b459b'), tone: config.reviewEnabled ? 'ok' as const : 'neutral' as const },
    { key: 'lock' as const, label: t('console.guard.groups.lock'), value: t(config.conversationLockEnabled ? 'console.enabled' : 'console.disabled'), detail: config.conversationLockEnabled ? t('console.guard.lockHours', { hours: config.conversationLockTtlHours }) : t('console.guard.vb9314a8f11'), tone: config.conversationLockEnabled ? 'ok' as const : 'neutral' as const },
    { key: 'learning' as const, label: t('console.guard.groups.learning'), value: t(config.learningEnabled ? 'console.enabled' : 'console.disabled'), detail: t('console.guard.vc3648a9001'), tone: config.learningEnabled ? 'ok' as const : 'neutral' as const },
  ]
})
const hourly = computed(() => {
  const buckets = (data.value?.summary.hourly ?? []).map(item => ({ hour: fmtClock(Date.parse(item.start)).slice(0, 2), block: item.blocked, warn: item.warned, allow: item.allowed }))
  return { buckets, max: Math.max(1, ...buckets.map(item => item.block + item.warn + item.allow)) }
})
const categories = computed(() => {
  const rows = data.value?.summary.categories ?? []
  const max = Math.max(1, ...rows.map(item => item.count))
  return rows.map(item => ({ name: guardCategoryLabel(item.category), n: item.count, pct: item.count / max * 100 }))
})
const recent = computed(() => data.value?.recent.items.map(row => ({ ...row, id: row.requestId })) ?? [])
// 最近触发就地打开只读详情，可在详情内切换为处置。
const selected = ref<string | null>(null), position = ref(0)
function openRecent(id: string) { position.value = recent.value.findIndex(row => row.requestId === id); selected.value = id }
function moveRecent(offset: number) { const next = recent.value[position.value + offset]; if (next) { position.value += offset; selected.value = next.requestId } }
const profiles = computed(() => data.value?.profiles.map(row => ({ ...row, id: row.key + '/' + row.protocol })) ?? [])
// 列宽为基准宽度，合计约 1000px；口径说明放在表头悬停提示中。
const profileCols = computed<TableColumn[]>(() => [
  { key: 'key', label: t('console.guard.profileColumns.key'), minWidth: '140px' },
  { key: 'protocol', label: t('console.guard.profileColumns.protocol'), width: '110px' },
  ...(['requests', 'rule_blocked', 'restriction_blocked', 'warned', 'policy_rejections', 'refusals'] as const).map(key => ({ key, label: t('console.guard.profileColumns.' + key), hint: t('console.guard.profileHints.' + key), width: key === 'policy_rejections' ? '104px' : '88px', kind: 'number' as const })),
  { key: 'maximum_score', label: t('console.guard.profileColumns.maximum_score'), width: '72px', kind: 'number' },
  { key: 'last_triggered_at', label: t('console.guard.profileColumns.last_triggered_at'), width: '100px', kind: 'time' },
])
// 数字下钻到“该密钥 + 对应处置”的日志；限制拦截与拒答没有对应的处置筛选，只按密钥筛选。
const profileAction: Record<string, string | undefined> = { rule_blocked: 'block', warned: 'warn' }
const recentCols = computed<TableColumn[]>(() => [
  { key: 'startedAt', label: t('console.requests.columns.time'), width: '110px', kind: 'time' },
  { key: 'key', label: t('console.requests.dimensions.apiKey'), width: '18%' },
  { key: 'protocol', label: t('console.guard.v635146483b') },
  { key: 'category', label: t('console.guard.ruleFields.category'), width: '16%' },
  { key: 'action', label: t('console.guard.recentColumns.action'), width: '150px' },
])
</script>
<template>
  <div class="go">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <AttentionBar :items="health" :title="t('console.guard.health.title')" />
    <!-- 请求统计使用近 24 小时，人工待办与当前限制独立读取完整保留范围。 -->
    <UOverview :items="kpis">
      <template #hint="{ item }">
        {{ item.hint }}
        <button v-if="item.key === 'total' && data?.pending" type="button" class="go__missing" @click="showPending">{{ t('guardWorkflow.pendingCount', { count: formatNumber(data.pending) }) }}</button>
        <button v-if="item.key === 'total' && data?.restrictions" type="button" class="go__missing" @click="showRestrictions">{{ t(restrictionPaused(settings?.config) ? 'guardWorkflow.pausedCount' : 'guardWorkflow.restrictionCount', { count: formatNumber(data.restrictions) }) }}</button>
      </template>
    </UOverview>

    <CardRow cap cols="minmax(0, 1fr)">
      <!-- 防护状态：一行四格的紧凑状态条，色点表示是否生效；点击任一格打开对应配置分组 -->
      <UCard :title="t('console.guard.protection')" :description="t('console.guard.vca1a6d7932')" flush>
        <div class="go__st">
          <button v-for="s in status" :key="s.key" type="button" @click="emit('config', s.key)">
            <span class="go__st-label">{{ s.label }}</span>
            <StatusText :tone="s.tone">{{ s.value }}</StatusText>
            <span class="go__st-detail" :title="s.detail">{{ s.detail }}</span>
          </button>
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
      <template #actions><UButton size="sm" @click="showTriggered">{{ t('console.viewAll') }}</UButton></template>
      <UTable :columns="recentCols" :rows="recent" :loading="loading" @row-click="row => openRecent(row.requestId)">
        <template #cell-startedAt="{ row }"><span class="faint">{{ fmtRelative(Date.parse(row.startedAt)) }}</span></template>
        <template #cell-key="{ row }">{{ row.clientKeyName ?? row.clientKeyId }}</template>
        <template #cell-protocol="{ row }"><div class="go__m"><ProviderMark :provider="row.protocol ?? 'unknown'" :label="false" :size="14" bare /><span class="mono">{{ row.model }}</span></div></template>
        <template #cell-category="{ row }"><UValue :value="row.assessment?.categoryNames.map(guardCategoryLabel).join(', ') || null" :unknown-hint="t('console.guard.v692bf9768a')" /></template>
        <template #cell-action="{ row }"><StatusText :tone="actionTone[row.assessment?.action ?? 'missing']">{{ actionLabel(row.assessment?.action) }}</StatusText><span v-if="row.assessment?.mode === 'observe' && row.assessment.wouldAction !== 'allow'" class="faint go__w">{{ t('console.guard.v0c544fef08') }}{{ actionLabel(row.assessment?.wouldAction) }}</span></template>
      </UTable>
    </UCard>
    <UCard :title="t('console.guard.tabs.profiles')" :description="t('console.guard.profilesHint')" flush>
      <UTable :columns="profileCols" :rows="profiles" :loading="loading" :interactive="false">
        <template #cell-key="{ row }"><UButton size="sm" variant="ghost" @click="showKey(row.key)">{{ row.client_key_name ?? row.key }}</UButton></template>
        <template #cell-protocol="{ row }"><ProviderMark :provider="row.protocol" /></template>
        <template v-for="key in (['requests', 'rule_blocked', 'restriction_blocked', 'warned', 'policy_rejections', 'refusals'] as const)" :key="key" #[`cell-${key}`]="{ row }"><button v-if="row[key]" type="button" class="go__num mono" @click="showProfile(row.key, row.protocol, profileAction[key])">{{ formatNumber(row[key]) }}</button><span v-else class="mono faint">0</span></template>
        <template #cell-maximum_score="{ row }"><UValue :value="row.maximum_score" /></template>
        <template #cell-last_triggered_at="{ row }"><span v-if="row.last_triggered_at" :title="formatDate(row.last_triggered_at)">{{ fmtRelative(Date.parse(row.last_triggered_at)) }}</span><span v-else class="faint">—</span></template>
        <template #empty><p class="faint go__empty">{{ t('console.guard.noProfiles') }}</p></template>
      </UTable>
    </UCard>
    <p class="faint go__ms">{{ t('console.guard.v654955ab03') }} {{ data?.summary.summary.averageLocalMs == null ? '—' : formatNumber(data.summary.summary.averageLocalMs) + ' ms' }}</p>
    <GuardRecordDialog :request-id="selected" :index="Math.max(0, position)" :total="recent.length" read-only @close="selected = null" @prev="moveRecent(-1)" @next="moveRecent(1)" @saved="state.refreshRange()" />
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
/* 1px 间隙露出底色作为分隔线：宽时一行四格，窄时自动折成两行，分隔线始终完整 */
.go__st { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 1px; background: var(--line); border-radius: 0 0 var(--radius-lg) var(--radius-lg); overflow: hidden; }
.go__st button { display: grid; gap: 4px; align-content: start; min-width: 0; padding: var(--space-3) var(--space-5); border: 0; background: var(--surface); text-align: left; cursor: pointer; color: var(--text); font: inherit; transition: background var(--dur-fast) var(--ease); }
.go__st button:hover { background: var(--surface-hover); }
.go__st-label { font-size: var(--text-xs); color: var(--text-3); }
.go__st-detail { font-size: var(--text-xs); color: var(--text-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.go__cats { margin: 0; padding: 0; list-style: none; display: grid; gap: var(--space-2); }
.go__cats li { display: grid; grid-template-columns: 140px 1fr 32px; align-items: center; gap: var(--space-3); font-size: var(--text-sm); }
.go__cats b { text-align: right; }
.go__m { display: flex; align-items: center; gap: 6px; }
.go__w { margin-left: 8px; font-size: var(--text-xs); }
.go__ms { font-size: var(--fs-hint); }
.go__num { padding: 0; border: 0; background: none; font: inherit; color: var(--text); text-decoration: underline dotted; text-underline-offset: 3px; cursor: pointer; }
.go__empty { padding: var(--space-4) var(--space-5); }
</style>
