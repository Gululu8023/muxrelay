<script setup lang="ts">
import { Settings2 } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented, USwitch } from '@/ui'
import { CARD_FIELDS, cloneSettings, useSystemSettings } from '@/composables/useSystemSettings'
import { t } from '@/i18n'
import AccessSection from './AccessSection.vue'
import PlatformColumns from '@/patterns/PlatformColumns.vue'
import RetentionField from '@/patterns/RetentionField.vue'
import SettingCard from '@/patterns/SettingCard.vue'
import SettingGrid from '@/patterns/SettingGrid.vue'
import SettingRow from '@/patterns/SettingRow.vue'
const { draft: d, saved, saving, isCardChanged: ch, resetCard, invalidSections, openEditors } = useSystemSettings()
const strategies = ['smart', 'quota_reset_priority', 'round_robin', 'sticky'] as const
const smartKeys = ['loadWeight', 'quotaWeight', 'healthWeight', 'latencyWeight', 'resetWeight', 'queueWeight'] as const
const affinities = ['relaxed', 'preferred', 'strict'] as const
const dialog = ref<'smart' | 'quota' | null>(null)
const draftSmart = ref(cloneSettings(d.value.smartScheduling)), draftWindows = ref(cloneSettings(d.value.quotaResetWindowWeights))
watch(dialog, (value, previous) => { if (!!value !== !!previous) openEditors.value += value ? 1 : -1 }, { flush: 'sync' })
onScopeDispose(() => { if (dialog.value) openEditors.value-- })
function openDialog(value: 'smart' | 'quota') {
  draftSmart.value = cloneSettings(d.value.smartScheduling)
  // 两种调度的窗口权重是独立配置；打开或确认一个策略不能覆盖另一个策略。
  draftWindows.value = cloneSettings(value === 'smart' ? d.value.smartScheduling.resetWindowWeights : d.value.quotaResetWindowWeights)
  dialog.value = value
}
const weightValid = (value: number) => Number.isFinite(value) && value >= 0 && value <= 10 && Math.round(value * 10) / 10 === value
const smartWeightsValid = (weights: typeof draftSmart.value) => smartKeys.every(key => weightValid(weights[key])) && smartKeys.some(key => weights[key] > 0)
// 双方各自清零不同系数，逐字段合并后可能全部为零。主草稿也要校验，保留合并结果供手动修正。
const smartInvalid = computed(() => !smartWeightsValid(d.value.smartScheduling))
const weightError = computed(() => {
  if (Object.values(draftWindows.value).some(value => !weightValid(value))) return t('console.settings.weightError')
  if (dialog.value === 'smart' && !smartWeightsValid(draftSmart.value)) return t('console.settings.smartError')
  return ''
})
function applyWeights() {
  if (weightError.value || saving.value) return
  if (dialog.value === 'smart') d.value.smartScheduling = { ...cloneSettings(draftSmart.value), resetWindowWeights: cloneSettings(draftWindows.value) }
  else d.value.quotaResetWindowWeights = cloneSettings(draftWindows.value)
  dialog.value = null
}
function restoreDefaults() {
  if (!saved.value) return
  draftSmart.value = cloneSettings(saved.value.smartSchedulingDefaults)
  draftWindows.value = cloneSettings(dialog.value === 'smart' ? saved.value.smartSchedulingDefaults.resetWindowWeights : saved.value.quotaResetWindowWeightsDefaults)
}
const number = (value: string) => value.trim() === '' ? NaN : Number(value)
const numericLimits = {
  maxConcurrentPerAccount: [0, 4294967295], maxAccountRotations: [0, 31],
  maxWaitingPerKey: [0, 1000], maxWaitingPerAccount: [0, 1000],
  keyQueueTimeoutSeconds: [1, 120], accountQueueTimeoutSeconds: [1, 120], maxRetryAfterSeconds: [0, 4294967295],
  qualityCheckFirstResponseTimeoutSeconds: [30, 3600], qualityCheckIdleTimeoutSeconds: [30, 3600],
  openaiSessionAffinityTtlHours: [1, 720], anthropicSessionAffinityTtlHours: [1, 720],
  openaiGuardianReservedConcurrency: [0, 4294967295], resetCreditLeadMinutes: [1, 1440],
} as const
const invalidNumbers = computed(() => Object.entries(numericLimits).filter(([key, range]) => {
  const value = d.value[key as keyof typeof numericLimits]
  return !Number.isSafeInteger(value) || value < range[0] || value > range[1]
}).map(([key]) => key))
const weeklyInvalid = computed(() => d.value.resetCreditMaxWeeklyRemainingPercent !== null && (!Number.isInteger(d.value.resetCreditMaxWeeklyRemainingPercent) || d.value.resetCreditMaxWeeklyRemainingPercent < 0 || d.value.resetCreditMaxWeeklyRemainingPercent > 100))
watch([invalidNumbers, weeklyInvalid, smartInvalid], ([invalid, weekly, smart]) => { invalidSections.value.runtime = invalid.length > 0 || weekly || smart }, { immediate: true })

const STRATEGIES = computed(() => strategies.map(value => ({ value, title: t('console.settings.strategy.' + value), desc: t('console.settings.strategyHint.' + value), gear: value === 'smart' || value === 'quota_reset_priority' })))
const SMART_LABELS = computed(() => ([
  { key: 'loadWeight', label: t('console.settings.weights.loadWeight'), group: 'state' },
  { key: 'healthWeight', label: t('console.settings.weights.healthWeight'), group: 'state' },
  { key: 'latencyWeight', label: t('console.settings.weights.latencyWeight'), group: 'state' },
  { key: 'quotaWeight', label: t('console.settings.weights.quotaWeight'), group: 'quota' },
  { key: 'resetWeight', label: t('console.settings.weights.resetWeight'), group: 'quota' },
  { key: 'queueWeight', label: t('console.settings.weights.queueWeight'), group: 'queue' },
] as const))
const AFF = computed(() => affinities.map(value => ({ value, label: t('console.settings.affinity.' + value) })))
const AFF_HELP = computed(() => Object.fromEntries(affinities.map(value => [value, t('console.settings.affinityHelp.' + value)])))
const cron = computed({ get: () => d.value.accountWarmupCron, set: (value: string) => { d.value.accountWarmupCron = value } })
const resetMode = computed({ get: () => d.value.resetCreditOnLowWeeklyQuota ? 'weekly' : 'expiring', set: (value: string) => { d.value.resetCreditOnLowWeeklyQuota = value === 'weekly' } })
const onQueueFail = computed({ get: () => d.value.switchAccountOnQueueFailure ? 'switch' : 'error', set: (value: string) => { d.value.switchAccountOnQueueFailure = value === 'switch' } })
const resetWeekly = computed({ get: () => d.value.resetCreditMaxWeeklyRemainingPercent == null ? '' : String(d.value.resetCreditMaxWeeklyRemainingPercent), set: (value: string) => { d.value.resetCreditMaxWeeklyRemainingPercent = value.trim() ? number(value) : null } })
</script>
<template>
  <div class="rt">
    <UNotice v-if="invalidNumbers.length || weeklyInvalid" tone="danger">{{ t('console.settings.invalidFields') }} {{ invalidNumbers.map(key => t('console.settings.fields.' + key)).join(', ') }}</UNotice>
    <SettingCard id="rotation" :title="t('console.dashboard.strategy')" :description="t('console.settings.rotationHint')" :changed="ch('rotation')" @undo="resetCard('rotation')">
      <UNotice v-if="smartInvalid" tone="danger">{{ t('console.settings.smartError') }}</UNotice>
      <div class="rt__strategies" role="radiogroup" :aria-label="t('console.dashboard.strategy')">
        <div v-for="s in STRATEGIES" :key="s.value" class="rt__s" :class="{ 'is-on': d.rotationStrategy === s.value }">
          <button type="button" role="radio" :aria-checked="d.rotationStrategy === s.value" class="rt__sb" @click="d.rotationStrategy = s.value"><b>{{ s.title }}</b><span>{{ s.desc }}</span></button>
          <button v-if="s.gear" type="button" class="rt__gear" :aria-label="t('console.settings.v2c307f1e74', { value0: s.title })" @click="openDialog(s.value === 'smart' ? 'smart' : 'quota')"><Settings2 :size="15" /></button>
        </div>
      </div>
    </SettingCard>

    <SettingCard id="concurrency" :title="t('console.settings.cards.concurrency')" :description="t('console.settings.concurrencyHint')" flush :changed="ch('concurrency')" @undo="resetCard('concurrency')">
      <SettingGrid>
        <SettingRow id="c-def" :label="t('console.dashboard.defaultConcurrency')" :description="t('console.settings.vde94205225')"><UInput :model-value="String(d.maxConcurrentPerAccount)" type="number" align="end" :aria-label="t('console.dashboard.defaultConcurrency')" mono @update:model-value="v => (d.maxConcurrentPerAccount = number(v))" /></SettingRow>
        <SettingRow id="c-rot" :label="t('console.settings.fields.maxAccountRotations')" :description="t('console.settings.v2785d02a08')"><UInput :model-value="String(d.maxAccountRotations)" type="number" align="end" :aria-label="t('console.settings.fields.maxAccountRotations')" mono @update:model-value="v => (d.maxAccountRotations = number(v))" /></SettingRow>
        <SettingRow id="c-kq" :label="t('console.settings.fields.maxWaitingPerKey')" :description="t('console.settings.v62d619bec7')"><UInput :model-value="String(d.maxWaitingPerKey)" type="number" align="end" :aria-label="t('console.settings.fields.maxWaitingPerKey')" mono @update:model-value="v => (d.maxWaitingPerKey = number(v))" /></SettingRow>
        <SettingRow id="c-kt" :label="t('console.settings.va301b2b6ff')" :description="t('console.settings.v87993a00ed')"><UInput :model-value="String(d.keyQueueTimeoutSeconds)" type="number" align="end" :aria-label="t('console.settings.va301b2b6ff')" mono :unit="t('console.units.seconds')" @update:model-value="v => (d.keyQueueTimeoutSeconds = number(v))" /></SettingRow>
        <SettingRow id="c-aq" :label="t('console.settings.fields.maxWaitingPerAccount')" :description="t('console.settings.v7dd1f3a5f3')"><UInput :model-value="String(d.maxWaitingPerAccount)" type="number" align="end" :aria-label="t('console.settings.fields.maxWaitingPerAccount')" mono @update:model-value="v => (d.maxWaitingPerAccount = number(v))" /></SettingRow>
        <SettingRow id="c-at" :label="t('console.settings.v7bc1371798')" :description="t('console.settings.v87993a00ed')"><UInput :model-value="String(d.accountQueueTimeoutSeconds)" type="number" align="end" :aria-label="t('console.settings.v7bc1371798')" mono :unit="t('console.units.seconds')" @update:model-value="v => (d.accountQueueTimeoutSeconds = number(v))" /></SettingRow>
        <SettingRow id="c-rw" :label="t('console.settings.v12365e7a0a')" :description="t('console.settings.v60be299b93')"><UInput :model-value="String(d.maxRetryAfterSeconds)" type="number" align="end" :aria-label="t('console.settings.v12365e7a0a')" mono :unit="t('console.units.seconds')" @update:model-value="v => (d.maxRetryAfterSeconds = number(v))" /></SettingRow>
        <SettingRow id="c-of" :label="t('console.settings.v3747102b49')" :description="t('console.settings.v4100608185')"><USegmented v-model="onQueueFail" :options="[{ label: t('console.settings.v056b2d17ae'), value: 'error' }, { label: t('console.settings.va92aca0061'), value: 'switch' }]" :aria-label="t('console.settings.v3747102b49')" /></SettingRow>
        <SettingRow id="rv" :label="t('console.settings.vd3c3e5b227')" :description="t('console.settings.guardianHint')"><UInput :model-value="String(d.openaiGuardianReservedConcurrency)" type="number" align="end" :aria-label="t('console.settings.vd3c3e5b227')" mono @update:model-value="v => (d.openaiGuardianReservedConcurrency = number(v))" /></SettingRow>
      </SettingGrid>
    </SettingCard>

    <SettingCard id="qualityCheck" :title="t('quality.title')" :description="t('console.settings.qualityCheckHint')" flush :changed="ch('qualityCheck')" @undo="resetCard('qualityCheck')">
      <SettingGrid>
        <SettingRow v-for="key in CARD_FIELDS.qualityCheck" :id="key" :key="key" :label="t('console.settings.fields.' + key)"
          :description="t(invalidNumbers.includes(key) ? 'console.settings.qualityTimeoutError' : 'console.settings.hints.' + key)"
          :changed="d[key] !== saved?.[key]" @undo="saved && (d[key] = saved[key])">
          <UInput :model-value="String(d[key])" type="number" :min="numericLimits[key][0]" :max="numericLimits[key][1]" step="1" align="end" :aria-label="t('console.settings.fields.' + key)" :aria-invalid="invalidNumbers.includes(key)" mono :unit="t('console.units.seconds')" @update:model-value="v => (d[key] = number(v))" />
        </SettingRow>
      </SettingGrid>
    </SettingCard>

    <SettingCard id="affinity" :title="t('console.settings.cards.affinity')" :description="t('console.settings.affinityHint')" flush :changed="ch('affinity')" @undo="resetCard('affinity')">
      <PlatformColumns>
        <template #openai>
          <SettingRow id="af-o-mode" :label="t('console.settings.affinityMode')" :description="AFF_HELP[d.openaiAccountAffinity]"><USegmented v-model="d.openaiAccountAffinity" :options="[...AFF]" :aria-label="t('console.settings.vb57827ec9f')" /></SettingRow>
          <SettingRow id="af-o-h" :label="t('console.settings.affinityHours')" :description="t('console.settings.affinityHoursHint')"><UInput :model-value="String(d.openaiSessionAffinityTtlHours)" type="number" align="end" :unit="t('console.units.hours')" :aria-label="t('console.settings.fields.openaiSessionAffinityTtlHours')" mono @update:model-value="v => (d.openaiSessionAffinityTtlHours = number(v))" /></SettingRow>
        </template>
        <template #anthropic>
          <SettingRow id="af-a-mode" :label="t('console.settings.affinityMode')" :description="AFF_HELP[d.anthropicAccountAffinity]"><USegmented v-model="d.anthropicAccountAffinity" :options="[...AFF]" :aria-label="t('console.settings.v2a2d2520fe')" /></SettingRow>
          <SettingRow id="af-a-h" :label="t('console.settings.affinityHours')" :description="t('console.settings.affinityHoursHint')"><UInput :model-value="String(d.anthropicSessionAffinityTtlHours)" type="number" align="end" :unit="t('console.units.hours')" :aria-label="t('console.settings.fields.anthropicSessionAffinityTtlHours')" mono @update:model-value="v => (d.anthropicSessionAffinityTtlHours = number(v))" /></SettingRow>
        </template>
      </PlatformColumns>
    </SettingCard>

    <AccessSection />

    <SettingCard id="codex" :title="t('console.settings.cards.codex')" :description="t('console.settings.maintenanceHint')" flush :changed="ch('codex')" @undo="resetCard('codex')">
      <PlatformColumns>
        <template #openai>
          <SettingGrid :title="t('console.settings.warmup')">
            <SettingRow id="wu-on" :label="t('console.settings.warmupEnabled')" :description="t('console.settings.warmupHint')"><USwitch v-model="d.accountWarmupEnabled" :label="t('console.settings.warmupEnabled')" /></SettingRow>
            <SettingRow id="wu-cron" :label="t('console.backup.fields.cronExpression')" :description="d.accountWarmupEnabled ? t('console.settings.cronHint') : t('console.settings.vb86f5d1769')" :dimmed="!d.accountWarmupEnabled"><UInput v-model="cron" class="is-wide" :disabled="!d.accountWarmupEnabled" placeholder="0 8 * * *" :aria-label="t('console.backup.fields.cronExpression')" mono /></SettingRow>
            <SettingRow id="wu-model" :label="t('console.settings.warmupModel')" :description="d.accountWarmupEnabled ? t('console.settings.veb48bdd965') : t('console.settings.vb86f5d1769')" :dimmed="!d.accountWarmupEnabled"><UInput :model-value="d.accountWarmupModel ?? ''" @update:model-value="value => d.accountWarmupModel = value || null" class="is-wide" :disabled="!d.accountWarmupEnabled" :aria-label="t('console.settings.warmupModel')" mono /></SettingRow>
          </SettingGrid>
          <SettingGrid :title="t('console.settings.vd83d6d34be')">
            <SettingRow id="rc-mode" :label="t('console.settings.resetMode')" :description="t('console.settings.resetHint')"><USegmented v-model="resetMode" :options="[{ label: t('console.settings.expiring'), value: 'expiring' }, { label: t('console.settings.weekly'), value: 'weekly' }]" :aria-label="t('console.settings.resetMode')" /></SettingRow>
            <SettingRow id="rc-lead" :label="t('console.settings.fields.resetCreditLeadMinutes')" :description="resetMode === 'expiring' ? t('console.settings.resetLeadHint') : t('console.settings.v541ff14fb8')" :dimmed="resetMode !== 'expiring'"><UInput :model-value="String(d.resetCreditLeadMinutes)" type="number" align="end" :disabled="resetMode !== 'expiring'" :aria-label="t('console.settings.fields.resetCreditLeadMinutes')" mono :unit="t('console.units.minutes')" @update:model-value="v => (d.resetCreditLeadMinutes = number(v))" /></SettingRow>
            <SettingRow id="rc-max" :label="t('console.settings.resetWeekly')" :description="resetMode === 'expiring' ? t('console.settings.v3cf8aa2117') : t('console.settings.weeklyHint')"><UInput v-model="resetWeekly" type="number" align="end" unit="%" unlimited-hint :aria-label="t('console.settings.resetWeekly')" mono /></SettingRow>
          </SettingGrid>
        </template>
        <template #anthropic>
          <SettingGrid :title="t('console.settings.warmup')">
            <SettingRow id="claude-wu-on" :label="t('console.settings.warmupEnabled')" :description="t('console.settings.warmupHint')"><USwitch v-model="d.anthropicAccountWarmupEnabled" :label="t('console.settings.warmupEnabled')" /></SettingRow>
            <SettingRow id="claude-wu-cron" :label="t('console.backup.fields.cronExpression')" :description="d.anthropicAccountWarmupEnabled ? t('console.settings.cronHint') : t('console.settings.vb86f5d1769')" :dimmed="!d.anthropicAccountWarmupEnabled"><UInput v-model="d.anthropicAccountWarmupCron" class="is-wide" :disabled="!d.anthropicAccountWarmupEnabled" placeholder="0 8 * * *" :aria-label="t('console.backup.fields.cronExpression')" mono /></SettingRow>
            <SettingRow id="claude-wu-model" :label="t('console.settings.warmupModel')" :description="d.anthropicAccountWarmupEnabled ? t('console.settings.veb48bdd965') : t('console.settings.vb86f5d1769')" :dimmed="!d.anthropicAccountWarmupEnabled"><UInput :model-value="d.anthropicAccountWarmupModel ?? ''" @update:model-value="value => d.anthropicAccountWarmupModel = value || null" class="is-wide" :disabled="!d.anthropicAccountWarmupEnabled" :aria-label="t('console.settings.warmupModel')" mono /></SettingRow>
          </SettingGrid>
        </template>
      </PlatformColumns>
    </SettingCard>

    <SettingCard id="retention" :title="t('console.settings.cards.retention')" :description="t('console.settings.retentionHint')" :changed="ch('retention')" flush @undo="resetCard('retention')">
      <SettingGrid>
        <SettingRow id="rr" :label="t('console.requests.records')" :description="t('console.settings.v825165ed77')"><RetentionField v-model="d.usageRetentionDays" :max="30" :label="t('console.requests.records')" /></SettingRow>
        <SettingRow id="ro" :label="t('console.settings.fields.opsEventRetentionDays')" :description="t('console.settings.v8fca53c03a')"><RetentionField v-model="d.opsEventRetentionDays" :max="30" :label="t('console.settings.fields.opsEventRetentionDays')" /></SettingRow>
        <SettingRow id="ra" :label="t('console.audit.title')" :description="t('console.settings.vcde50d28f0')"><RetentionField v-model="d.auditRetentionDays" :max="365" :label="t('console.audit.title')" /></SettingRow>
      </SettingGrid>
    </SettingCard>

    <UDialog :open="!!dialog" :title="dialog === 'smart' ? t('console.settings.v62f59621ee') : t('console.settings.va3b3528719')" :description="t('console.settings.weightHint')" size="md" @close="dialog = null">
      <!-- 实体表单版式（与密钥等弹窗一致）：标签在上，同组系数三栏并排；取值规则只在第一个分组的 note 里写一次 -->
      <!-- 分区间距由外层 grid gap 提供（见 UFormSection 约定）；错误提示保留在外，沿用原间距 -->
      <div class="rt__form">
        <template v-if="dialog === 'smart'">
          <UFormSection :title="t('console.settings.ve46b0272bd')" :note="t('console.settings.v5a36488a55')">
            <UFormGrid :columns="3">
              <UField v-for="f in SMART_LABELS.filter(x => x.group === 'state')" :key="f.key" :label="f.label"><UInput :model-value="String(draftSmart[f.key])" type="number" :aria-label="f.label" mono @update:model-value="v => (draftSmart[f.key] = number(v))" /></UField>
            </UFormGrid>
          </UFormSection>
          <UFormSection :title="t('console.settings.v2a43626742')">
            <UFormGrid :columns="3">
              <UField v-for="f in SMART_LABELS.filter(x => x.group !== 'state')" :key="f.key" :label="f.label"><UInput :model-value="String(draftSmart[f.key])" type="number" :aria-label="f.label" mono @update:model-value="v => (draftSmart[f.key] = number(v))" /></UField>
            </UFormGrid>
          </UFormSection>
        </template>
        <UFormSection :title="t('console.settings.resetWindows')" :note="dialog === 'quota' ? t('console.settings.resetWindowsHint') : undefined">
          <UFormGrid :columns="3">
            <UField :label="t('console.settings.windows.fiveHour')"><UInput :model-value="String(draftWindows.fiveHour)" type="number" :aria-label="t('console.settings.v51088748c9')" mono @update:model-value="v => (draftWindows.fiveHour = number(v))" /></UField>
            <UField :label="t('console.settings.windows.weekly')"><UInput :model-value="String(draftWindows.weekly)" type="number" :aria-label="t('console.settings.v2ce678920c')" mono @update:model-value="v => (draftWindows.weekly = number(v))" /></UField>
            <UField :label="t('console.settings.windows.monthly')"><UInput :model-value="String(draftWindows.monthly)" type="number" :aria-label="t('console.settings.v033907042c')" mono @update:model-value="v => (draftWindows.monthly = number(v))" /></UField>
          </UFormGrid>
        </UFormSection>
      </div>
      <UNotice v-if="weightError" tone="danger" class="rt__n">{{ weightError }}</UNotice>
      <template #footer>
        <UButton variant="ghost" @click="restoreDefaults">{{ t('console.settings.vd2988f3cc5') }}</UButton>
        <span class="rt__sp" />
        <UButton @click="dialog = null">{{ t('console.cancel') }}</UButton>
        <UButton variant="primary" @click="applyWeights">{{ t('console.confirm') }}</UButton>
      </template>
    </UDialog>
  </div>
</template>

<style scoped>
.rt { display: grid; gap: var(--space-4); }
.rt__strategies { display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: var(--space-3); }
.rt__s { position: relative; border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); transition: border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease); }
.rt__s.is-on { border-color: var(--accent); background: var(--accent-soft); }
.rt__sb { display: grid; gap: 4px; width: 100%; padding: var(--space-3) var(--space-4); border: 0; background: none; text-align: left; color: var(--text); cursor: pointer; }
.rt__sb span { font-size: var(--text-sm); color: var(--text-2); padding-right: 24px; }
.rt__gear { position: absolute; top: 8px; right: 8px; display: grid; place-items: center; width: 26px; height: 26px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text-3); cursor: pointer; }
.rt__gear:hover { background: var(--surface-hover); color: var(--text); }
.rt__form { display: grid; gap: var(--space-5); }
.rt__n { margin-top: var(--space-3); }
.rt__g { margin-top: var(--space-3); }
.rt__sp { flex: 1; }
</style>
