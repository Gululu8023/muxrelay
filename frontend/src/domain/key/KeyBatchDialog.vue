<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UCheckbox, UDialog, UInput, UNotice, UPagination, USegmented, USelect } from '@/ui'
import SettingList from '@/patterns/SettingList.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import KeyProfileEditor from './KeyProfileEditor.vue'
import { batchUpdateApiKeys, getApiKey } from '@/api/modules/keys'
import type { ApiKey, KeyBatchChanges, ProviderProfiles } from '@/api/modules/keys'
import { getAccountGroupOptions } from '@/api/modules/groups'
import { ApiError } from '@/api/request'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, formatUsd, t } from '@/i18n'

const props = defineProps<{ items: ApiKey[] | null }>()
const emit = defineEmits<{ close: [], saved: [ids: string[]] }>()
const limits = ['dailyLimitUsd', 'weeklyLimitUsd', 'maxConcurrency', 'requestsPerMinute'] as const
type Limit = typeof limits[number]
const limitLabels: Record<Limit, string> = { dailyLimitUsd: 'daily', weeklyLimitUsd: 'weekly', maxConcurrency: 'concurrency', requestsPerMinute: 'rpm' }
const touched = ref<Limit[]>([]), values = ref<Record<Limit, string>>({ dailyLimitUsd: '', weeklyLimitUsd: '', maxConcurrency: '', requestsPerMinute: '' })
const enabled = ref('preserve'), scope = ref('preserve'), groups = ref<string[]>([]), groupPage = ref(1), groupSearch = ref('')
const applyProfiles = ref<string[]>([]), profiles = ref<ProviderProfiles>({}), seed = ref('')
const error = ref(''), busy = ref(false), stopped = ref(false)
type Result = { key: ApiKey, state: 'pending' | 'success' | 'failed' | 'conflict' | 'skipped' | 'unknown', message: string, latest?: ApiKey }
const results = ref<Result[]>([]), checking = ref<string | null>(null)
let controller = new AbortController()
watch(() => props.items, items => {
  controller.abort(); controller = new AbortController()
  if (!items) return
  touched.value = []; values.value = { dailyLimitUsd: '', weeklyLimitUsd: '', maxConcurrency: '', requestsPerMinute: '' }
  enabled.value = 'preserve'; scope.value = 'preserve'; groups.value = []; groupPage.value = 1; groupSearch.value = ''
  profiles.value = {}; applyProfiles.value = []; seed.value = ''; error.value = ''; busy.value = false; checking.value = null
  results.value = items.map(key => ({ key, state: 'pending', message: '' }))
}, { immediate: true })
onScopeDispose(() => controller.abort())
watch(groupSearch, () => { groupPage.value = 1 })
const { data: groupOptions, loading: groupsLoading, error: groupError, refresh: refreshGroups } = useRemoteData(signal => props.items && scope.value === 'groups' ? getAccountGroupOptions({
  page: groupPage.value, pageSize: 50, search: groupSearch.value.trim() || undefined,
}, { signal, silent: true }) : Promise.resolve(null))
function toggle<T>(items: T[], value: T, checked: boolean) { return checked ? [...new Set([...items, value])] : items.filter(item => item !== value) }
const hasChanges = computed(() => touched.value.length || enabled.value !== 'preserve' || scope.value !== 'preserve' || applyProfiles.value.length || seed.value.trim())
const remaining = computed(() => results.value.filter(item => item.state !== 'success'))
const blocked = computed(() => remaining.value.some(item => item.state === 'conflict' || item.state === 'unknown'))
function changes(): KeyBatchChanges | null {
  const next: KeyBatchChanges = {}
  for (const field of touched.value) {
    const value = values.value[field].trim()
    if (field === 'dailyLimitUsd' || field === 'weeklyLimitUsd') {
      if (value && !/^\d{1,10}(\.\d{1,10})?$/.test(value)) { error.value = t('console.key.amountInvalid'); return null }
      next[field] = value || '0'
    } else {
      if (value && (!/^\d+$/.test(value) || !Number.isSafeInteger(Number(value)))) { error.value = t('console.key.integerInvalid'); return null }
      next[field] = Number(value || '0')
    }
  }
  if (enabled.value !== 'preserve') next.enabled = enabled.value === 'enabled'
  if (scope.value !== 'preserve') {
    if (scope.value === 'groups' && !groups.value.length) { error.value = t('console.key.groupsRequired'); return null }
    next.groupIds = scope.value === 'all' ? [] : [...groups.value]
  }
  if (applyProfiles.value.length) next.providerRequestProfileOverrides = Object.fromEntries(applyProfiles.value.map(provider => [provider, profiles.value[provider] ?? null]))
  if (seed.value.trim()) {
    if (!/^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(seed.value.trim())) { error.value = t('console.key.seedInvalid'); return null }
    next.installationSeed = seed.value.trim()
  }
  return next
}
async function save() {
  if (busy.value || blocked.value || !hasChanges.value || !remaining.value.length) return
  error.value = ''
  const patch = changes()
  if (!patch) return
  const signal = controller.signal, queue = [...remaining.value], saved: string[] = []
  busy.value = true; stopped.value = false
  for (const item of queue) {
    if (signal.aborted || stopped.value) { item.state = 'skipped'; continue }
    item.state = 'pending'; item.message = ''; item.latest = undefined
    try {
      // 逐把调用已有事务命令，部分字段在服务端合并；版本检查失败不影响其他已确认成功的项。
      await batchUpdateApiKeys({ ...patch, ids: [item.key.id], expectedUpdatedAt: { [item.key.id]: item.key.updatedAt } }, { signal, silent: true })
      item.state = 'success'; saved.push(item.key.id)
    } catch (cause) {
      const rejected = cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408
      item.state = cause instanceof ApiError && cause.status === 409 ? 'conflict' : rejected ? 'failed' : 'unknown'
      item.message = operationError(cause)
      if (!rejected) stopped.value = true
    }
  }
  busy.value = false
  if (!signal.aborted && saved.length) emit('saved', saved)
}
async function check(item: Result) {
  if (checking.value || busy.value) return
  const signal = controller.signal
  checking.value = item.key.id
  try { const latest = await getApiKey(item.key.id, { signal, silent: true }); if (!signal.aborted) item.latest = latest }
  catch (cause) { if (!signal.aborted) item.message = operationError(cause) }
  finally { if (!signal.aborted) checking.value = null }
}
function accept(item: Result) {
  if (!item.latest) return
  item.key = item.latest; item.latest = undefined; item.state = 'pending'; item.message = ''
}
</script>
<template>
  <UDialog :open="!!items" :title="t('console.key.bulk.title', { count: items?.length ?? 0 })" size="lg" @close="!busy && emit('close')">
    <div class="kb">
      <UNotice tone="info">{{ t('console.key.bulk.hint') }}</UNotice>
      <UNotice v-if="error || groupError" tone="danger">{{ error || groupError }}<UButton v-if="groupError" @click="refreshGroups">{{ t('console.retry') }}</UButton></UNotice>
      <fieldset :disabled="busy || !remaining.length">
        <SettingList>
          <SettingRow v-for="field in limits" :id="'kb-' + field" :key="field" :label="t('console.key.' + limitLabels[field])">
            <div class="kb__field"><UCheckbox :model-value="touched.includes(field)" :label="t('console.key.bulk.applyField', { field: t('console.key.' + limitLabels[field]) })" @update:model-value="value => touched = toggle(touched, field, value)" /><UInput v-model="values[field]" :disabled="!touched.includes(field)" :aria-label="t('console.key.' + limitLabels[field])" :placeholder="t('console.key.bulk.zero')" /></div>
          </SettingRow>
          <SettingRow id="kb-status" :label="t('console.key.status')"><USelect v-model="enabled" :options="['preserve', 'enabled', 'disabled'].map(value => ({ value, label: t(value === 'preserve' ? 'console.key.bulk.preserve' : 'console.' + value) }))" :aria-label="t('console.key.status')" /></SettingRow>
          <SettingRow id="kb-scope" :label="t('console.key.scope')"><USegmented v-model="scope" :options="[{ value: 'preserve', label: t('console.key.bulk.preserve') }, { value: 'all', label: t('console.key.allAccounts') }, { value: 'groups', label: t('console.key.groupAccounts') }]" :aria-label="t('console.key.scope')" /></SettingRow>
          <SettingRow v-if="scope === 'groups'" id="kb-groups" :label="t('console.key.selectedGroups', { count: groups.length })"><template #below><UInput v-model="groupSearch" :aria-label="t('console.group.search')" :placeholder="t('console.group.search')" /><div class="kb__groups"><label v-for="group in groupOptions?.items ?? []" :key="group.id"><UCheckbox :label="group.name" :disabled="groupsLoading" :model-value="groups.includes(group.id)" @update:model-value="value => groups = toggle(groups, group.id, value)" />{{ group.name }}</label></div><UPagination v-model:page="groupPage" :page-size="50" :sizes="[50]" :total="groupOptions?.page.total ?? 0" :disabled="groupsLoading" /></template></SettingRow>
          <SettingRow id="kb-profiles" :label="t('console.key.identity')" :description="t('console.key.bulk.profilesHint')"><template #below><div class="kb__groups"><label v-for="provider in ['openai', 'anthropic']" :key="provider"><UCheckbox :label="provider" :model-value="applyProfiles.includes(provider)" @update:model-value="value => applyProfiles = toggle(applyProfiles, provider, value)" />{{ provider }}</label></div><KeyProfileEditor v-if="applyProfiles.length" v-model="profiles" :disabled="busy" /></template></SettingRow>
          <SettingRow id="kb-seed" :label="t('console.key.seed')" :description="t('console.key.bulk.seedHint')"><template #below><UInput v-model="seed" :aria-label="t('console.key.seed')" :placeholder="t('console.key.bulk.preserve')" /></template></SettingRow>
        </SettingList>
      </fieldset>
      <UNotice v-if="blocked" tone="warn">{{ t('console.key.bulk.reconcileHint') }}</UNotice>
      <div v-for="item in results" :key="item.key.id" class="kb__result">
        <b>{{ item.key.name }}</b><span>{{ t(item.state === 'conflict' ? 'console.key.bulk.conflict' : 'console.' + item.state) }}</span>
        <p v-if="item.message">{{ item.message }}</p>
        <UButton v-if="item.state === 'conflict' || item.state === 'unknown'" :disabled="busy || !!checking" :loading="checking === item.key.id" @click="check(item)">{{ t('console.group.checkLatest') }}</UButton>
        <div v-if="item.latest" class="kb__latest"><p>{{ item.latest.name }} · {{ formatDate(item.latest.updatedAt) }} · {{ t(item.latest.enabled ? 'console.enabled' : 'console.disabled') }}</p><p>{{ formatUsd(item.latest.dailyLimitUsd) }} / {{ formatUsd(item.latest.weeklyLimitUsd) }} · {{ t('console.key.concurrency') }} {{ item.latest.maxConcurrency }} · RPM {{ item.latest.requestsPerMinute }}</p><p>{{ item.latest.groups.map(group => group.name).join(', ') || t('console.key.allAccounts') }}</p><pre>{{ JSON.stringify(item.latest.providerRequestProfileOverrides, null, 2) }}</pre><UButton @click="accept(item)">{{ t('console.key.bulk.accept') }}</UButton></div>
      </div>
    </div>
    <template #footer><UButton v-if="busy" :disabled="stopped" @click="stopped = true">{{ t('console.key.stop') }}</UButton><UButton v-else @click="emit('close')">{{ t('console.close') }}</UButton><UButton variant="primary" :loading="busy" :disabled="blocked || !hasChanges || !remaining.length" @click="save">{{ t('console.key.bulk.save', { count: remaining.length }) }}</UButton></template>
  </UDialog>
</template>
<style scoped>
.kb { display: grid; gap: var(--space-3); }
.kb fieldset { border: 0; margin: 0; padding: 0; min-width: 0; }
.kb__field, .kb__groups label { display: flex; align-items: center; gap: 8px; }
.kb__groups { display: flex; gap: 12px; padding: 12px 0; flex-wrap: wrap; }
.kb__result { display: grid; grid-template-columns: 1fr auto; gap: 6px; border-top: 1px solid var(--line); padding-top: 8px; }
.kb__result p, .kb__latest { grid-column: 1 / -1; }
.kb__latest pre { font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; max-height: 160px; overflow: auto; }
</style>
