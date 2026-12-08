<script setup lang="ts">
import { LocateFixed, Plus, Trash2 } from '@lucide/vue'
import { computed, nextTick, onScopeDispose, ref, watch } from 'vue'
import { UButton, UIconButton, UInput, UNotice, USwitch } from '@/ui'
import { useSystemSettings } from '@/composables/useSystemSettings'
import { detectRequestLocation } from '@/api/modules/settings/runtime'
import { operationError } from '@/utils/errors'
import { formatDate, t } from '@/i18n'
import { getDashboardWireProfiles } from '@/api/modules/dashboard'
import { useRemoteData } from '@/composables/useRemoteData'
import StatusText from '@/domain/shared/StatusText.vue'
import KeyProfileEditor from '@/domain/key/KeyProfileEditor.vue'
import PlatformColumns from '@/patterns/PlatformColumns.vue'
import SettingCard from '@/patterns/SettingCard.vue'
import SettingGrid from '@/patterns/SettingGrid.vue'
import SettingRow from '@/patterns/SettingRow.vue'
const { draft: d, saving, isCardChanged: ch, resetCard, invalidSections, openEditors, readonlyRevision } = useSystemSettings()
const { data: identity, error: identityError } = useRemoteData(signal => { void readonlyRevision.value; return getDashboardWireProfiles({ signal, silent: true }) }, { cache: 'settings.identities', key: () => 'identities' })
const profile = (provider: string) => identity.value?.wireProfiles.find(value => value.provider === provider)
const detecting = ref(false), detectionError = ref(''), detected = ref(false), controller = new AbortController()
watch(detecting, value => { openEditors.value += value ? 1 : -1 }, { flush: 'sync' })
onScopeDispose(() => { controller.abort(); if (detecting.value) openEditors.value-- })
async function detect() {
  if (detecting.value || saving.value) return
  const signal = controller.signal
  detecting.value = true; detectionError.value = ''; detected.value = false
  try {
    const result = await detectRequestLocation({ signal, silent: true })
    if (signal.aborted) return
    if (result.status === 'detected') { d.value.requestLocation = result.location; d.value.requestLocationEnabled = true; detected.value = true }
    else detectionError.value = result.status === 'failed' ? result.message : t('console.settings.locationNotDetected')
  } catch (cause) { if (!signal.aborted) detectionError.value = operationError(cause) }
  finally { if (!signal.aborted) detecting.value = false }
}
type Provider = 'openai' | 'anthropic'
type Mapping = { from: string, to: string }
const rows = ref<Record<Provider, Mapping[]>>({ openai: [], anthropic: [] })
const mapKey = (provider: Provider) => provider === 'openai' ? 'modelMappings' : 'anthropicModelMappings'
let publishing = false
watch(() => [d.value.modelMappings, d.value.anthropicModelMappings], ([openai, anthropic]) => {
  if (publishing) return
  rows.value = { openai: Object.entries(openai!).map(([from, to]) => ({ from, to })), anthropic: Object.entries(anthropic!).map(([from, to]) => ({ from, to })) }
}, { immediate: true, flush: 'sync' })
const sourceCounts = computed(() => Object.fromEntries((['openai', 'anthropic'] as const).map(provider => {
  const counts = new Map<string, number>()
  for (const row of rows.value[provider]) counts.set(row.from, (counts.get(row.from) ?? 0) + 1)
  return [provider, counts]
})) as Record<Provider, Map<string, number>>)
function rowError(provider: Provider, index: number) {
  const row = rows.value[provider][index]!
  if (!row.from && !row.to) return ''
  if (!row.from || !row.to) return t('console.settings.mappingRequired')
  if ([row.from, row.to].some(value => new TextEncoder().encode(value).length > 256 || /[\x00-\x1f\x7f]/.test(value))) return t('console.settings.mappingInvalid')
  return (sourceCounts.value[provider].get(row.from) ?? 0) > 1 ? t('console.settings.mappingDuplicate') : ''
}
watch(rows, () => {
  const invalid = (['openai', 'anthropic'] as const).some(provider => rows.value[provider].filter(row => row.from || row.to).length > 512 || rows.value[provider].some((_, index) => !!rowError(provider, index)))
  invalidSections.value.mapping = invalid
  if (invalid) return
  // 无效行留在本地草稿，不静默丢弃；只有完整、无重复的映射才能进入保存命令。
  publishing = true
  for (const provider of ['openai', 'anthropic'] as const) d.value[mapKey(provider)] = Object.fromEntries(rows.value[provider].filter(row => row.from || row.to).map(row => [row.from, row.to]))
  publishing = false
}, { deep: true, flush: 'sync' })
async function add(provider: Provider) {
  if (!hasBlank(provider)) rows.value[provider].push({ from: '', to: '' })
  await nextTick()
  const index = rows.value[provider].findIndex(row => !row.from && !row.to)
  document.querySelector<HTMLInputElement>('[data-map="' + provider + '-' + index + '"] input')?.focus()
}
const refreshInvalid = computed(() => [d.value.refreshMarginSeconds, d.value.refreshConcurrency].some(value => !Number.isSafeInteger(value) || value <= 0) || d.value.refreshConcurrency > 4294967295)
watch(refreshInvalid, value => { invalidSections.value.refresh = value }, { immediate: true })
const number = (value: string) => value.trim() ? Number(value) : NaN

const mapRows = (provider: Provider) => rows.value[provider]
const hasBlank = (provider: Provider) => rows.value[provider].some(row => !row.from && !row.to)
function remove(provider: Provider, index: number) { rows.value[provider].splice(index, 1) }
const location = computed(() => d.value.requestLocation)
</script>
<template>
  <div class="up">
    <UNotice v-if="identityError" tone="danger">{{ identityError }}</UNotice>
    <SettingCard id="identity" :title="t('console.settings.cards.identity')" :description="t('console.settings.identityHint')" flush :changed="ch('identity')" @undo="resetCard('identity')">
      <PlatformColumns><template v-for="provider in (['openai', 'anthropic'] as const)" :key="provider" #[provider]><KeyProfileEditor v-model="d.providerRequestProfiles" scope="global" :fixed-provider="provider" :disabled="saving" /><div class="up__ver"><StatusText :tone="profile(provider)?.release?.status === 'check_failed' ? 'danger' : profile(provider)?.release?.status === 'review_required' ? 'warn' : 'neutral'">{{ t('console.dashboard.releaseStates.' + (profile(provider)?.release?.status ?? 'unchecked')) }}</StatusText><span>{{ t('console.settings.cards.identity') }} <b class="mono">{{ profile(provider)?.version ?? '—' }}</b></span><span>{{ t('console.dashboard.latest') }} <b class="mono">{{ profile(provider)?.release?.latestVersion ?? '—' }}</b></span><span class="up__ver-at">{{ t('console.dashboard.checkedAt') }} <span class="mono">{{ profile(provider)?.release?.checkedAt ? formatDate(profile(provider)!.release!.checkedAt!) : '—' }}</span></span></div></template></PlatformColumns>
    </SettingCard>

    <SettingCard id="refresh" :title="t('console.settings.cards.refresh')" :description="t('console.settings.refreshHint')" flush :changed="ch('refresh')" @undo="resetCard('refresh')">
      <UNotice v-if="refreshInvalid" tone="danger">{{ t('console.settings.positiveInteger') }}</UNotice>
      <SettingGrid>
        <SettingRow id="rf-m" :label="t('console.settings.v63f6a46dac')" :description="t('console.settings.vdf764fe045')"><UInput :model-value="String(d.refreshMarginSeconds)" type="number" align="end" :unit="t('console.units.seconds')" :aria-label="t('console.settings.v63f6a46dac')" mono @update:model-value="v => (d.refreshMarginSeconds = number(v))" /></SettingRow>
        <SettingRow id="rf-c" :label="t('console.settings.fields.refreshConcurrency')" :description="t('console.settings.v5d4655181e')"><UInput :model-value="String(d.refreshConcurrency)" type="number" align="end" :aria-label="t('console.settings.fields.refreshConcurrency')" mono @update:model-value="v => (d.refreshConcurrency = number(v))" /></SettingRow>
      </SettingGrid>
    </SettingCard>

    <SettingCard id="location" :title="t('console.settings.cards.location')" :description="t('console.settings.locationHint')" flush :changed="ch('location')" @undo="resetCard('location')">
      <template #actions><UButton size="sm" :loading="detecting" @click="detect"><template #icon><LocateFixed :size="14" /></template>{{ t('console.settings.detectLocation') }}</UButton></template>
      <UNotice v-if="detectionError" tone="danger">{{ detectionError }}</UNotice>
      <UNotice v-if="detected" tone="info">{{ t('console.settings.locationDraft') }}</UNotice>
      <SettingGrid>
        <SettingRow id="lc-on" :label="t('console.settings.locationEnabled')" :description="t('console.settings.v760f84e57a')"><USwitch v-model="d.requestLocationEnabled" :label="t('console.settings.locationEnabled')" /></SettingRow>
        <SettingRow id="lc-c" :label="t('console.settings.location.country')" :description="t('common.vab4261cb8d')" :dimmed="!d.requestLocationEnabled"><UInput :model-value="location.country" align="end" :disabled="!d.requestLocationEnabled" :aria-label="t('console.settings.location.country')" mono @update:model-value="v => (d.requestLocation.country = v.toUpperCase())" /></SettingRow>
        <SettingRow id="lc-tz" :label="t('console.settings.location.timezone')" :description="t('console.settings.vc3b7cca0cb')" :dimmed="!d.requestLocationEnabled"><UInput v-model="d.requestLocation.timezone" class="is-wide" :disabled="!d.requestLocationEnabled" :aria-label="t('common.vb5d72c5c00')" mono /></SettingRow>
        <SettingRow id="lc-r" :label="t('console.settings.location.region')" :dimmed="!d.requestLocationEnabled"><UInput v-model="d.requestLocation.region" class="is-wide" :disabled="!d.requestLocationEnabled" :aria-label="t('console.settings.location.region')" /></SettingRow>
        <SettingRow id="lc-city" :label="t('console.settings.location.city')" :dimmed="!d.requestLocationEnabled"><UInput v-model="d.requestLocation.city" class="is-wide" :disabled="!d.requestLocationEnabled" :aria-label="t('console.settings.location.city')" /></SettingRow>
      </SettingGrid>
    </SettingCard>

    <SettingCard id="mapping" :title="t('console.settings.cards.mapping')" :description="t('console.settings.mappingHint')" flush :changed="ch('mapping') || invalidSections.mapping" @undo="resetCard('mapping')">
      <PlatformColumns>
        <template v-for="pf in (['openai', 'anthropic'] as const)" :key="pf" #[`${pf}-actions`]>
          <UButton size="sm" variant="ghost" @click="add(pf)"><template #icon><Plus :size="13" /></template>{{ t('console.settings.addMapping') }}</UButton>
        </template>
        <template v-for="pf in (['openai', 'anthropic'] as const)" :key="pf" #[pf]>
          <p v-if="!mapRows(pf).length" class="faint up__none">{{ t('console.settings.v5459511514') }}</p>
          <ul v-else class="up__map">
            <li v-for="(r, i) in mapRows(pf)" :key="i">
              <span :data-map="`${pf}-${i}`"><UInput v-model="r.from" :placeholder="t('console.requests.fields.requestedModel')" :aria-label="t('console.settings.vd8c702508c', { value0: i + 1 })" mono /></span>
              <span class="faint">→</span>
              <UInput v-model="r.to" :placeholder="t('console.requests.fields.upstreamModel')" :aria-label="t('console.settings.vbcc25b3cf9', { value0: i + 1 })" mono />
              <UIconButton :label="t('console.settings.removeMapping')" size="sm" tone="danger" @click="remove(pf, i)"><Trash2 :size="15" /></UIconButton>
              <span v-if="rowError(pf, i)" class="up__err">{{ rowError(pf, i) }}</span>
            </li>
          </ul>
          <p v-if="hasBlank(pf)" class="faint up__hint">{{ t('console.settings.vfc1fb67652') }}</p>
        </template>
      </PlatformColumns>
    </SettingCard>
  </div>
</template>

<style scoped>
.up { display: grid; gap: var(--space-4); }
.up__preview { margin: var(--space-3) var(--pad-card) var(--pad-card); display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: var(--space-3); padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.up__preview code { word-break: break-all; color: var(--text); }
.up__none, .up__hint { margin: 0; padding: var(--space-3) var(--pad-card); font-size: var(--text-sm); }
.up__hint { padding-top: 0; font-size: var(--fs-hint); }
.up__map { margin: 0; padding: var(--space-3) var(--pad-card); list-style: none; display: grid; gap: var(--space-2); align-content: start; }
.up__map li { display: grid; grid-template-columns: 1fr auto 1fr auto; align-items: center; gap: var(--space-2); }
.up__err { grid-column: 1 / -1; color: var(--danger); font-size: var(--fs-hint); }
.up__ver { display: flex; align-items: center; gap: var(--space-4); margin: calc(var(--space-2) * -1) var(--pad-card) var(--pad-card); font-size: var(--text-sm); color: var(--text-2); }
.up__ver b { color: var(--text); font-weight: 600; }
.up__ver-at { margin-left: auto; }
</style>
