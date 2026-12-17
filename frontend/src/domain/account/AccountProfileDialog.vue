<script setup lang="ts">
import { RefreshCw } from '@lucide/vue'
import { computed, ref } from 'vue'
import { UBadge, UButton, UCard, UDialog, UNotice, USegmented, UValue } from '@/ui'
import CopyText from '@/domain/shared/CopyText.vue'
import { accountLabel } from './accountLabel'
import type { Account } from '@/api/modules/accounts'
import type { AccountLocalActivity } from '@/api/modules/accounts/personal-info'
import { getAccountLocalActivity, getAccountPersonalInfo } from '@/api/modules/accounts'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, i18n, t } from '@/i18n'
const props = defineProps<{ account: Account | null }>()
const label = computed(() => accountLabel(props.account))
const emit = defineEmits<{ close: [] }>()
const mode = ref<'daily' | 'weekly' | 'cumulative'>('daily')
const localAccountId = computed(() => props.account?.provider === 'anthropic' && props.account.authenticationKind === 'oauth' ? props.account.id : null)
const { data: response, pending: profilePending, error, refresh: refreshProfile } = useRemoteData(
  signal => props.account ? getAccountPersonalInfo({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null),
  { key: () => props.account?.id },
)
// 留存请求与官方资料独立加载，订阅查询失败时仍可查看本地活动。
const { data: activity, pending: activityPending, error: activityError, refresh: refreshActivity } = useRemoteData(
  signal => localAccountId.value ? getAccountLocalActivity({ accountId: localAccountId.value }, { signal, silent: true }) : Promise.resolve(null),
  { key: () => localAccountId.value },
)
const refreshing = computed(() => profilePending.value || activityPending.value)
function refresh() {
  refreshProfile()
  if (localAccountId.value) refreshActivity()
}
const data = computed(() => {
  if (!response.value || !props.account) return null
  const { basicProfile: basic, profile, subscription } = response.value
  return {
    displayName: profile?.displayName?.trim() || basic?.name?.trim() || label.value,
    stats: profile?.summary, calendar: profile?.activityCalendar,
    basic: [
      { label: t('console.guard.ruleFields.name'), value: basic?.name ?? null }, { label: t('console.account.v97eb336585'), value: basic?.email ?? null },
      { label: t('console.account.v0fe5ee2cee'), value: basic?.upstreamUserId ?? null }, { label: t('console.requests.fields.accountId'), value: basic?.upstreamAccountId ?? null },
      { label: t('common.v1a3f0617d6'), value: profile?.username ?? null },
    ],
    subscription: subscription ? [
      { label: t('console.backup.columns.status'), value: subscription.status }, { label: t('console.account.v6ac384f6fa'), value: subscription.billingPeriod },
      { label: t('console.quotaCell.billing'), value: subscription.billingType }, { label: t('console.guard.lockColumns.expires_at'), value: subscription.expiresAt ? formatDate(subscription.expiresAt) : null },
      { label: t('console.account.v7002230ef3'), value: subscription.willRenew == null ? null : t(subscription.willRenew ? 'console.enabled' : 'console.disabled') },
    ] : null,
    insights: profile ? [
      { label: t('console.account.v89463ad498'), value: profile.activityInsights.fastModePercent == null ? null : formatNumber(profile.activityInsights.fastModePercent) + '%' },
      { label: t('common.vc8c14507b2'), value: profile.activityInsights.reasoningEffort },
      { label: t('console.account.v19e5d51e77'), value: profile.activityInsights.reasoningEffortPercent == null ? null : formatNumber(profile.activityInsights.reasoningEffortPercent) + '%' },
      { label: t('console.account.v5414c4f0cf'), value: profile.activityInsights.skillsExplored == null ? null : formatNumber(profile.activityInsights.skillsExplored) },
      { label: t('console.account.v2e2ce08988'), value: profile.activityInsights.totalSkillsUsed == null ? null : formatNumber(profile.activityInsights.totalSkillsUsed) },
      { label: t('console.account.v8928e073dc'), value: profile.activityInsights.totalThreads == null ? null : formatNumber(profile.activityInsights.totalThreads) },
    ] : [],
    invocations: (profile?.activityInsights.invocations ?? []).map(item => ({ name: item.skillName ?? item.pluginName ?? item.skillId ?? item.pluginId ?? '—', kind: item.type, count: item.usageCount })),
  }
})
const hasActivity = computed(() => !!response.value?.profile)
// 不足 1 小时只显示分钟，避免「0 小时 N 分钟」撑宽统计格
const dur = (ms: number | null) => {
  if (ms == null) return null
  const hours = Math.floor(ms / 3600_000), minutes = Math.floor(ms % 3600_000 / 60_000)
  return hours ? t('console.account.prototype.duration', { hours, minutes }) : t('console.account.prototype.durationMinutes', { minutes })
}
const modeOptions = computed(() => [{ label: t('console.account.vfd7b67c923'), value: 'daily' }, { label: t('console.settings.windows.weekly'), value: 'weekly' }, { label: t('console.account.v23585a2033'), value: 'cumulative' }])
// 按当前模式把每周的日 Token 换算为格子值：每日原值、所在周已过天数的日均或截至当天的累计；未来日期为 -1（隐藏）。
function modeCells(weeks: Array<Array<{ tokens: number, isFuture?: boolean }>>) {
  let cumulative = 0
  return weeks.map(week => {
    const elapsed = week.filter(cell => !cell.isFuture)
    const average = elapsed.length ? elapsed.reduce((sum, cell) => sum + cell.tokens, 0) / elapsed.length : 0
    return week.map(cell => {
      if (cell.isFuture) return -1
      cumulative += cell.tokens
      return mode.value === 'daily' ? cell.tokens : mode.value === 'weekly' ? average : cumulative
    })
  })
}
const cells = computed(() => modeCells((data.value?.calendar?.weeks ?? []).map(week => week.cells)))
const maxCell = computed(() => Math.max(1, ...cells.value.flat()))
function level(value: number, max = maxCell.value) { if (value < 0) return 'x'; if (value === 0) return '0'; const ratio = value / max; return ratio > .75 ? '4' : ratio > .5 ? '3' : ratio > .25 ? '2' : '1' }
type LocalDay = AccountLocalActivity['days'][number]
type LocalUsage = { tokens: number | null, peak: number | null, incomplete: boolean, days: number }
const emptyUsage: LocalUsage = { tokens: null, peak: null, incomplete: false, days: 0 }
function addDay(usage: LocalUsage, day: LocalDay): LocalUsage {
  // 无请求日计入周均分母，但不提供 Token 观测。有请求却整日未记录的日期不参与日均。
  const tokens = day.requestCount ? day.observedTokens : null
  const missing = day.requestCount > 0 && tokens === null
  return {
    tokens: tokens === null ? usage.tokens : (usage.tokens ?? 0) + tokens,
    peak: tokens === null ? usage.peak : Math.max(usage.peak ?? 0, tokens),
    incomplete: usage.incomplete || missing || day.incompleteTokenRequests > 0,
    days: usage.days + (missing ? 0 : 1),
  }
}
const local = computed(() => {
  if (!activity.value) return null
  const { days } = activity.value
  const requests = days.reduce((sum, day) => sum + day.requestCount, 0)
  const peak = Math.max(...days.map(day => day.requestCount))
  const usage = days.reduce(addDay, emptyUsage)
  // 部分日期未记录 Token 时合计只是已知部分；说明放在悬停提示里，标签保持简短，未知部分仍不计为零。
  const hint = usage.incomplete ? t(usage.tokens === null ? 'console.account.localActivity.unrecorded' : 'console.account.localActivity.observedOnly') : undefined
  // 服务端按部署时区从周日连续返回到今天，直接分周，避免浏览器时区改变归属日期；
  // 月份标签只取日期字符串里的月份，按 UTC 格式化，与 Codex 日历的「N月」写法一致。
  const monthFormat = new Intl.DateTimeFormat(i18n.global.locale.value, { month: 'short', timeZone: 'UTC' })
  const weeks = []
  for (let i = 0; i < days.length; i += 7) {
    const week = days.slice(i, i + 7)
    const first = week.find(day => day.date.endsWith('-01'))
    weeks.push({ days: week, month: first ? monthFormat.format(new Date(first.date + 'T00:00:00Z')) : '' })
  }
  return {
    requests, weeks,
    // 本地统计与 Codex 官方统计来源不同，按本地最可靠的请求数为主；Token 两项沿用官方统计的文案
    metrics: [
      { label: t('console.account.localActivity.requests'), value: formatNumber(requests) },
      { label: t('console.account.localActivity.activeDays'), value: formatNumber(days.filter(day => day.requestCount > 0).length) },
      { label: t('console.account.localActivity.peakRequests'), value: formatNumber(peak) },
      { label: t('console.quotaCell.cumulative'), value: usage.tokens, hint },
      { label: t('console.account.profileMetric.peakTokens'), value: usage.peak, hint },
    ],
  }
})
// 只有本地 Token 统计带悬停说明，官方统计项没有这个字段。
const metricHint = (item: { label: string, hint?: string }) => item.hint
// 部分观测的标记随本周或累计范围传递，后续有记录的日期不能补全此前的未知用量。
const localCells = computed(() => {
  let cumulative = emptyUsage
  return (local.value?.weeks ?? []).map(week => {
    if (mode.value === 'weekly') {
      const usage = week.days.reduce(addDay, emptyUsage)
      const average = { ...usage, tokens: usage.tokens === null ? null : usage.tokens / usage.days }
      return week.days.map(() => average)
    }
    return week.days.map(day => {
      if (mode.value === 'daily') return addDay(emptyUsage, day)
      cumulative = addDay(cumulative, day)
      return cumulative
    })
  })
})
const localMax = computed(() => Math.max(1, ...localCells.value.flat().flatMap(cell => cell.tokens === null ? [] : [cell.tokens])))
function localLevel(cell: LocalUsage) {
  if (cell.tokens === null) return cell.incomplete ? 'l-unknown' : 'l-empty'
  return 'l-' + level(cell.tokens, localMax.value) + (cell.incomplete ? ' is-partial' : '')
}
function localDayTitle(day: LocalDay, cell: LocalUsage) {
  if (cell.tokens === null && !cell.incomplete) return day.date + ' · ' + t('console.account.localActivity.noRequests')
  const tokens = cell.tokens === null ? t('console.account.localActivity.unrecorded')
    : formatNumber(cell.tokens) + ' Token' + (cell.incomplete ? ' · ' + t('console.account.localActivity.observedOnly') : '')
  return t('console.account.localActivity.day', { date: day.date, tokens, count: formatNumber(day.requestCount) })
}
const stats = computed(() => {
  const summary = data.value?.stats
  return [
    { label: t('console.quotaCell.cumulative'), value: summary?.totalTextTokens ?? null },
    { label: t('console.account.profileMetric.peakTokens'), value: summary?.peakTokens ?? null },
    { label: t('console.account.vcedb8b980e'), value: dur(summary?.longestTaskDurationMs ?? null) },
    { label: t('console.account.profileMetric.currentStreakDays'), value: summary?.currentStreakDays == null ? null : t('console.days', { days: summary.currentStreakDays }) },
    { label: t('console.account.profileMetric.longestStreakDays'), value: summary?.longestStreakDays == null ? null : t('console.days', { days: summary.longestStreakDays }) },
  ]
})
</script>

<template>
  <UDialog :open="!!account" :title="t('console.account.v38d86378fe', { value0: label })" size="xl" @close="emit('close')">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <div v-if="account && (data || localAccountId)" class="ap">
      <section class="ap__hero">
        <div class="ap__who">
          <span class="ap__avatar" aria-hidden="true">{{ label.slice(0, 1).toUpperCase() }}</span>
          <div>
            <b>{{ data?.displayName ?? label }}</b>
            <div><UBadge v-if="account.planType">{{ account.planTypeDisplay }}</UBadge> <UBadge v-if="localAccountId">{{ t('console.account.localActivity.source') }}</UBadge></div>
          </div>
        </div>
        <dl v-if="hasActivity || local?.requests" class="ap__stats">
          <div v-for="s in local?.metrics ?? stats" :key="s.label" :title="metricHint(s)"><dd><UValue :value="s.value" compact /></dd><dt>{{ s.label }}</dt></div>
        </dl>
        <UNotice v-else-if="localAccountId && !activityError" tone="info">{{ t(activityPending ? 'console.loading' : 'console.account.localActivity.empty') }}</UNotice>
        <UNotice v-else-if="localAccountId" tone="danger">{{ activityError }}</UNotice>
        <UNotice v-else-if="account.capabilities.profile && response?.profileError" tone="danger">{{ response.profileError }}</UNotice>
        <UNotice v-else tone="info">{{ t(account.capabilities.profile ? 'console.account.prototype.activityUnavailable' : 'console.account.prototype.noActivity') }}</UNotice>
      </section>

      <UCard v-if="data" :title="t('console.account.va4f5d73b22')">
        <dl class="ap__kv">
          <div v-for="b in data.basic" :key="b.label">
            <dt>{{ b.label }}</dt>
            <dd><CopyText v-if="b.value" :text="b.value" /><UValue v-else :value="null" :unknown-hint="t('console.account.v8b8bc4057c')" /></dd>
          </div>
        </dl>
      </UCard>

      <UCard v-if="data" :title="t('console.account.vd583f522f9')">
        <UNotice v-if="response?.subscriptionError" tone="danger">{{ response.subscriptionError }}</UNotice>
        <dl v-if="data.subscription" class="ap__kv ap__kv--5">
          <div v-for="b in data.subscription" :key="b.label"><dt>{{ b.label }}</dt><dd><UValue :value="b.value" /></dd></div>
        </dl>
        <p v-else class="faint">{{ t(account.authenticationKind === 'api_key' ? 'console.account.prototype.noSubscription' : 'console.account.prototype.subscriptionUnavailable') }}</p>
      </UCard>

      <UCard v-if="local" :title="t('console.account.vde0c227435')" :description="t('console.account.v538b337be3')">
        <template v-if="local.requests" #actions>
          <USegmented v-model="mode" :aria-label="t('console.account.v6d8be16b6d')" :options="modeOptions" />
        </template>
        <UNotice v-if="activityError && local.requests" tone="danger">{{ activityError }}</UNotice>
        <div v-if="local.requests" class="ap__local-calendar" :style="{ '--week-count': local.weeks.length }">
          <div class="ap__months"><span v-for="(week, i) in local.weeks" :key="i">{{ week.month }}</span></div>
          <div class="ap__heat" role="img" :aria-label="t('console.account.vb3bd8daf84')">
            <div v-for="(week, i) in local.weeks" :key="i" class="ap__week ap__week--local">
              <i v-for="(day, di) in week.days" :key="day.date" :class="localLevel(localCells[i]![di]!)" :title="localDayTitle(day, localCells[i]![di]!)" />
            </div>
          </div>
        </div>
      </UCard>

      <template v-if="data?.calendar">
        <UCard :title="t('console.account.vde0c227435')" :description="t('console.account.v538b337be3')">
          <template #actions>
            <USegmented v-model="mode" :aria-label="t('console.account.v6d8be16b6d')" :options="modeOptions" />
          </template>
          <div class="ap__months"><span v-for="(m, i) in data.calendar.weeks" :key="i">{{ m.monthLabel ?? '' }}</span></div>
          <div class="ap__heat" role="img" :aria-label="t('console.account.vb3bd8daf84')">
            <div v-for="(w, wi) in cells" :key="wi" class="ap__week">
              <i v-for="(v, di) in w" :key="di" :class="`l-${level(v)}`" :title="v < 0 ? '' : `${formatNumber(v)} Token`" />
            </div>
          </div>
        </UCard>

        <div class="card-row" style="--cols: 1fr 1fr">
          <UCard :title="t('console.account.v03373eb862')">
            <dl class="ap__list">
              <div v-for="i in data.insights" :key="i.label"><dt>{{ i.label }}</dt><dd class="mono"><UValue :value="i.value" /></dd></div>
            </dl>
          </UCard>
          <UCard :title="t('console.account.v6a038de149')">
            <dl v-if="data.invocations?.length" class="ap__list">
              <div v-for="i in data.invocations" :key="i.name"><dt><UBadge>{{ i.kind }}</UBadge> {{ i.name }}</dt><dd class="mono"><UValue :value="i.count" /> {{ t('console.account.prototype.runs') }}</dd></div>
            </dl>
            <p v-else class="faint">{{ t('console.account.v46ca86da52') }}</p>
          </UCard>
        </div>
      </template>
    </div>
    <template #footer>
      <!-- 查看类弹窗：工具按钮靠左，没有待完成操作，关闭为主按钮靠右。 -->
      <UButton class="ap__tool" :disabled="refreshing" @click="refresh"><template #icon><RefreshCw :size="14" :class="{ ap__spin: refreshing }" /></template>{{ t('console.account.v9695bcbc30') }}</UButton>
      <UButton variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton>
    </template>
  </UDialog>
</template>

<style scoped>
.ap { display: grid; gap: var(--space-4); }
.ap__hero { display: grid; grid-template-columns: auto 1fr; align-items: center; gap: var(--space-5); padding: var(--space-4); background: var(--surface-2); border-radius: var(--radius-lg); }
.ap__who { display: flex; align-items: center; gap: var(--space-3); }
.ap__who b { display: block; font-size: var(--text-lg); margin-bottom: 4px; }
.ap__avatar { width: 48px; height: 48px; display: grid; place-items: center; border-radius: 50%; background: var(--accent); color: var(--accent-contrast); font-size: 20px; font-weight: 700; }
.ap__tool { margin-right: auto; }
.ap__stats { margin: 0; display: grid; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); gap: var(--space-3); text-align: center; }
/* 值里混有「小时」「天」等中文单位，不用等宽字体（中文会退回衬线字体且字距过宽）；数字对齐由 UValue 的 .num 负责，值保持单行 */
.ap__stats dd { margin: 0; font-size: var(--text-lg); font-weight: 650; white-space: nowrap; }
.ap__stats dt { margin-top: 2px; font-size: var(--text-xs); color: var(--text-3); }
.ap__kv { margin: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-3) var(--space-5); }
.ap__kv--5 { grid-template-columns: repeat(5, minmax(0, 1fr)); }
.ap__kv dt { font-size: var(--text-xs); color: var(--text-3); margin-bottom: 2px; }
.ap__kv dd { margin: 0; font-size: var(--text-sm); word-break: break-all; }
.ap__months { display: grid; grid-template-columns: repeat(53, 1fr); font-size: 10px; color: var(--text-3); height: 14px; white-space: nowrap; }
.ap__heat { display: grid; grid-template-columns: repeat(53, 1fr); gap: 3px; }
.ap__local-calendar > :is(.ap__months, .ap__heat) { grid-template-columns: repeat(var(--week-count), minmax(0, 1fr)); column-gap: 3px; }
.ap__week { display: grid; gap: 3px; }
.ap__week--local { align-content: start; }
.ap__week i { aspect-ratio: 1; border-radius: 2px; background: var(--surface-2); }
.ap__week i.l-x { visibility: hidden; }
.ap__week i.l-1 { background: color-mix(in srgb, var(--accent) 25%, var(--surface-2)); }
.ap__week i.l-2 { background: color-mix(in srgb, var(--accent) 50%, var(--surface-2)); }
.ap__week i.l-3 { background: color-mix(in srgb, var(--accent) 75%, var(--surface-2)); }
.ap__week i.l-4 { background: var(--accent); }
.ap__week--local i.l-0 { box-shadow: inset 0 0 0 1px var(--line-strong); }
.ap__week--local i.l-unknown { background: repeating-linear-gradient(135deg, var(--surface-2) 0 3px, var(--line-strong) 3px 5px); }
.ap__week--local i.is-partial { background-image: linear-gradient(135deg, transparent 43%, var(--surface) 43% 57%, transparent 57%); }
.ap__list { margin: 0; display: grid; }
.ap__list > div { display: flex; justify-content: space-between; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.ap__list > div:last-child { border-bottom: 0; }
.ap__list dt { color: var(--text-2); }
.ap__list dd { margin: 0; }
.ap__spin { animation: ap-spin 0.8s linear infinite; }
@keyframes ap-spin { to { transform: rotate(360deg); } }
@media (max-width: 1100px) { .ap__hero { grid-template-columns: 1fr; } }
</style>
