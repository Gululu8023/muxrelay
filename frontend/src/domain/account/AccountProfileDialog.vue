<script setup lang="ts">
import { RefreshCw } from '@lucide/vue'
import { computed, ref } from 'vue'
import { UBadge, UButton, UCard, UDialog, UNotice, USegmented, UValue } from '@/ui'
import CopyText from '@/domain/shared/CopyText.vue'
import type { Account } from '@/api/modules/accounts'
import { getAccountPersonalInfo } from '@/api/modules/accounts'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, t } from '@/i18n'
import { fmtCompact } from '@/utils/format'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [] }>()
const mode = ref<'daily' | 'weekly' | 'cumulative'>('daily')
const { data: response, loading: refreshing, error, refresh } = useRemoteData(signal => props.account ? getAccountPersonalInfo({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
const data = computed(() => {
  if (!response.value || !props.account) return null
  const { basicProfile: basic, profile, subscription } = response.value
  return {
    displayName: profile?.displayName ?? basic?.name ?? props.account.name,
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
const dur = (ms: number | null) => ms == null ? null : t('console.account.prototype.duration', { hours: Math.floor(ms / 3600_000), minutes: Math.floor(ms % 3600_000 / 60_000) })
const cells = computed(() => {
  let cumulative = 0
  return (data.value?.calendar?.weeks ?? []).map(week => {
    const elapsed = week.cells.filter(cell => !cell.isFuture)
    const average = elapsed.length ? elapsed.reduce((sum, cell) => sum + cell.tokens, 0) / elapsed.length : 0
    return week.cells.map(cell => {
      if (cell.isFuture) return -1
      cumulative += cell.tokens
      return mode.value === 'daily' ? cell.tokens : mode.value === 'weekly' ? average : cumulative
    })
  })
})
const maxCell = computed(() => Math.max(1, ...cells.value.flat()))
function level(value: number) { if (value < 0) return 'x'; if (value === 0) return '0'; const ratio = value / maxCell.value; return ratio > .75 ? '4' : ratio > .5 ? '3' : ratio > .25 ? '2' : '1' }
const stats = computed(() => {
  const summary = data.value?.stats
  return [
    { label: t('console.quotaCell.cumulative'), value: summary?.totalTextTokens == null ? null : fmtCompact(summary.totalTextTokens) },
    { label: t('console.account.profileMetric.peakTokens'), value: summary?.peakTokens == null ? null : fmtCompact(summary.peakTokens) },
    { label: t('console.account.vcedb8b980e'), value: dur(summary?.longestTaskDurationMs ?? null) },
    { label: t('console.account.profileMetric.currentStreakDays'), value: summary?.currentStreakDays == null ? null : t('console.days', { days: summary.currentStreakDays }) },
    { label: t('console.account.profileMetric.longestStreakDays'), value: summary?.longestStreakDays == null ? null : t('console.days', { days: summary.longestStreakDays }) },
  ]
})
</script>

<template>
  <UDialog :open="!!account" :title="t('console.account.v38d86378fe', { value0: account?.name ?? '' })" size="xl" @close="emit('close')">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <div v-if="account && data" class="ap">
      <section class="ap__hero">
        <div class="ap__who">
          <span class="ap__avatar" aria-hidden="true">{{ account.name.slice(0, 1).toUpperCase() }}</span>
          <div>
            <b>{{ data.displayName }}</b>
            <div><UBadge v-if="account.planType">{{ account.planTypeDisplay }}</UBadge></div>
          </div>
        </div>
        <dl v-if="hasActivity" class="ap__stats">
          <div v-for="s in stats" :key="s.label"><dd class="mono"><UValue :value="s.value" /></dd><dt>{{ s.label }}</dt></div>
        </dl>
        <UNotice v-else-if="account.capabilities.profile && response?.profileError" tone="danger">{{ response.profileError }}</UNotice>
        <UNotice v-else tone="info">{{ t(account.capabilities.profile ? 'console.account.prototype.activityUnavailable' : 'console.account.prototype.noActivity') }}</UNotice>
      </section>

      <UCard :title="t('console.account.va4f5d73b22')">
        <dl class="ap__kv">
          <div v-for="b in data.basic" :key="b.label">
            <dt>{{ b.label }}</dt>
            <dd><CopyText v-if="b.value" :text="b.value" /><UValue v-else :value="null" :unknown-hint="t('console.account.v8b8bc4057c')" /></dd>
          </div>
        </dl>
      </UCard>

      <UCard :title="t('console.account.vd583f522f9')">
        <UNotice v-if="response?.subscriptionError" tone="danger">{{ response.subscriptionError }}</UNotice>
        <dl v-else-if="data.subscription" class="ap__kv ap__kv--5">
          <div v-for="b in data.subscription" :key="b.label"><dt>{{ b.label }}</dt><dd><UValue :value="b.value" /></dd></div>
        </dl>
        <p v-else class="faint">{{ t(account.authenticationKind === 'api_key' ? 'console.account.prototype.noSubscription' : 'console.account.prototype.subscriptionUnavailable') }}</p>
      </UCard>

      <template v-if="data.calendar">
        <UCard :title="t('console.account.vde0c227435')" :description="t('console.account.v538b337be3')">
          <template #actions>
            <USegmented v-model="mode" :aria-label="t('console.account.v6d8be16b6d')" :options="[{ label: t('console.account.vfd7b67c923'), value: 'daily' }, { label: t('console.settings.windows.weekly'), value: 'weekly' }, { label: t('console.account.v23585a2033'), value: 'cumulative' }]" />
          </template>
          <div class="ap__months"><span v-for="(m, i) in data.calendar.weeks" :key="i">{{ m.monthLabel ?? '' }}</span></div>
          <div class="ap__heat" role="img" :aria-label="t('console.account.vb3bd8daf84')">
            <div v-for="(w, wi) in cells" :key="wi" class="ap__week">
              <i v-for="(v, di) in w" :key="di" :class="`l-${level(v)}`" :title="v < 0 ? '' : `${fmtCompact(v)} Token`" />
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
      <UButton @click="emit('close')">{{ t('console.close') }}</UButton>
      <UButton :disabled="refreshing" @click="refresh"><template #icon><RefreshCw :size="14" :class="{ ap__spin: refreshing }" /></template>{{ t('console.account.v9695bcbc30') }}</UButton>
    </template>
  </UDialog>
</template>

<style scoped>
.ap { display: grid; gap: var(--space-4); }
.ap__hero { display: grid; grid-template-columns: auto 1fr; align-items: center; gap: var(--space-5); padding: var(--space-4); background: var(--surface-2); border-radius: var(--radius-lg); }
.ap__who { display: flex; align-items: center; gap: var(--space-3); }
.ap__who b { display: block; font-size: var(--text-lg); margin-bottom: 4px; }
.ap__avatar { width: 48px; height: 48px; display: grid; place-items: center; border-radius: 50%; background: var(--accent); color: var(--accent-contrast); font-size: 20px; font-weight: 700; }
.ap__stats { margin: 0; display: grid; grid-template-columns: repeat(5, 1fr); gap: var(--space-3); text-align: center; }
.ap__stats dd { margin: 0; font-size: var(--text-lg); font-weight: 650; }
.ap__stats dt { margin-top: 2px; font-size: var(--text-xs); color: var(--text-3); }
.ap__kv { margin: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-3) var(--space-5); }
.ap__kv--5 { grid-template-columns: repeat(5, minmax(0, 1fr)); }
.ap__kv dt { font-size: var(--text-xs); color: var(--text-3); margin-bottom: 2px; }
.ap__kv dd { margin: 0; font-size: var(--text-sm); word-break: break-all; }
.ap__months { display: grid; grid-template-columns: repeat(53, 1fr); font-size: 10px; color: var(--text-3); height: 14px; white-space: nowrap; }
.ap__heat { display: grid; grid-template-columns: repeat(53, 1fr); gap: 3px; }
.ap__week { display: grid; gap: 3px; }
.ap__week i { aspect-ratio: 1; border-radius: 2px; background: var(--surface-2); }
.ap__week i.l-x { visibility: hidden; }
.ap__week i.l-1 { background: color-mix(in srgb, var(--accent) 25%, var(--surface-2)); }
.ap__week i.l-2 { background: color-mix(in srgb, var(--accent) 50%, var(--surface-2)); }
.ap__week i.l-3 { background: color-mix(in srgb, var(--accent) 75%, var(--surface-2)); }
.ap__week i.l-4 { background: var(--accent); }
.ap__list { margin: 0; display: grid; }
.ap__list > div { display: flex; justify-content: space-between; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.ap__list > div:last-child { border-bottom: 0; }
.ap__list dt { color: var(--text-2); }
.ap__list dd { margin: 0; }
.ap__spin { animation: ap-spin 0.8s linear infinite; }
@keyframes ap-spin { to { transform: rotate(360deg); } }
@media (max-width: 1100px) { .ap__hero { grid-template-columns: 1fr; } }
</style>
