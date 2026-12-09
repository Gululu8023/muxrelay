<script setup lang="ts">
import { ChevronDown, CopyPlus, Dices } from '@lucide/vue'
import { computed, reactive, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import { getClientProfileOptions, getClaudeProfileOptions, previewClientProfile, previewClaudeProfile } from '@/api/modules/settings/profiles'
import KeyProfileEditor from './KeyProfileEditor.vue'
import type { ApiKey, ProviderProfiles } from '@/api/modules/keys'
import { createApiKey, getApiKey, updateApiKey } from '@/api/modules/keys'
import { ApiError } from '@/api/request'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { formatDate, formatUsd, t } from '@/i18n'

const props = defineProps<{ open: boolean, keyItem: ApiKey | null }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const toast = useToast()
const name = ref(''), label = ref(''), custom = ref(''), daily = ref(''), weekly = ref(''), conc = ref(''), rpm = ref('')
const scope = ref('all'), groupIds = ref<string[]>([]), profiles = ref<ProviderProfiles>({})
const advanced = ref(false), section = ref('basic'), expected = ref(''), latest = ref<ApiKey | null>(null)
const baselineProfiles = ref<ProviderProfiles>({})
const error = ref(''), saving = ref(false), checking = ref(false), conflict = ref(false), unknown = ref(false), createdSecret = ref('')
let controller = new AbortController()
function clone<T>(value: T): T { return JSON.parse(JSON.stringify(value)) as T }
function fill(item: ApiKey | null) {
  name.value = item?.name ?? ''; label.value = item?.label ?? ''; custom.value = ''
  daily.value = item?.dailyLimitUsd ?? ''; weekly.value = item?.weeklyLimitUsd ?? ''
  conc.value = String(item?.maxConcurrency ?? ''); rpm.value = String(item?.requestsPerMinute ?? '')
  groupIds.value = item?.groups.map(group => group.id) ?? []; scope.value = groupIds.value.length ? 'groups' : 'all'
  profiles.value = clone(item?.providerRequestProfileOverrides ?? {})
  baselineProfiles.value = clone(profiles.value)
  expected.value = item?.updatedAt ?? ''
}
watch(() => props.open, open => {
  controller.abort(); controller = new AbortController()
  createdSecret.value = ''; custom.value = ''; saving.value = false; checking.value = false
  if (open) {
    fill(props.keyItem); section.value = 'basic'; error.value = ''; conflict.value = false; unknown.value = false
    latest.value = null; advanced.value = false
  }
}, { immediate: true })
onScopeDispose(() => { controller.abort(); custom.value = ''; createdSecret.value = '' })
function close() { if (!saving.value) emit('close') }
function seed(provider: string) {
  const profile = profiles.value[provider], identity = (profile?.inherit as Record<string, unknown> | undefined) ?? profile
  return typeof identity?.installationSeed === 'string' ? identity.installationSeed : ''
}
function setSeed(provider: string, value: string) {
  const next = clone(profiles.value), current = next[provider]
  if (current && !current.inherit) {
    if (value) current.installationSeed = value
    else delete current.installationSeed
  } else if (value) next[provider] = { inherit: { installationSeed: value } }
  else delete next[provider]
  profiles.value = next
}
async function checkLatest() {
  if (!props.keyItem || checking.value) return
  const signal = controller.signal
  checking.value = true
  try { const result = await getApiKey(props.keyItem.id, { signal, silent: true }); if (!signal.aborted) latest.value = result }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) checking.value = false }
}
function reconcile(keep: boolean) {
  if (!latest.value) return
  if (keep) {
    expected.value = latest.value.updatedAt
    baselineProfiles.value = clone(latest.value.providerRequestProfileOverrides)
  }
  else fill(latest.value)
  latest.value = null; error.value = ''; conflict.value = false; unknown.value = false
}
function invalid(message: string, tab: string) { error.value = t(message); section.value = tab; return false }
function validate() {
  if (!name.value.trim()) return invalid('console.key.nameRequired', 'basic')
  if (custom.value && !/^[\x21-\x7E]+$/.test(custom.value)) return invalid('console.key.customInvalid', 'basic')
  if ([daily.value, weekly.value].some(value => value.trim() && !/^\d{1,10}(\.\d{1,10})?$/.test(value.trim()))) return invalid('console.key.amountInvalid', 'limits')
  if ([conc.value, rpm.value].some(value => value.trim() && (!/^\d+$/.test(value.trim()) || !Number.isSafeInteger(Number(value))))) return invalid('console.key.integerInvalid', 'limits')
  if (scope.value === 'groups' && !groupIds.value.length) return invalid('console.key.groupsRequired', 'scope')
  if (['openai', 'anthropic'].some(provider => seed(provider) && !/^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(seed(provider)))) return invalid('console.key.seedInvalid', 'advanced')
  return true
}
async function save() {
  if (saving.value || conflict.value || unknown.value || !validate()) return
  const signal = controller.signal, current = props.keyItem
  saving.value = true; error.value = ''
  try {
    const values = {
      name: name.value.trim(), label: label.value.trim() || null, groupIds: scope.value === 'all' ? [] : [...groupIds.value],
      maxConcurrency: Number(conc.value || '0'), requestsPerMinute: Number(rpm.value || '0'),
      dailyLimitUsd: daily.value.trim() || '0', weeklyLimitUsd: weekly.value.trim() || '0',
    }
    const changes: Record<string, Record<string, unknown> | null> = clone(profiles.value)
    if (current) {
      // 核对后的版本与覆盖基线一起更新，才能显式清除该版本新增的覆盖；409 不自动重放。
      for (const provider of Object.keys(baselineProfiles.value)) {
        if (!Object.hasOwn(changes, provider)) changes[provider] = null
      }
      await updateApiKey({ ...values, id: current.id, expectedUpdatedAt: expected.value, providerRequestProfileOverrides: changes }, { signal, silent: true })
      if (signal.aborted) return
      toast.push(t('console.saved'), 'success'); emit('saved'); emit('close')
    } else {
      const result = await createApiKey({ ...values, customKey: custom.value || undefined, providerRequestProfileOverrides: clone(profiles.value) }, { signal, silent: true })
      if (signal.aborted) return
      custom.value = ''; createdSecret.value = result.plaintextKey; emit('saved')
    }
  } catch (cause) {
    if (signal.aborted) return
    error.value = operationError(cause)
    conflict.value = !!current && cause instanceof ApiError && cause.status === 409
    unknown.value = !(cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
  } finally { if (!signal.aborted) saving.value = false }
}

const { data: identityCatalog, loading: identityLoading, error: identityError } = useRemoteData(async signal => {
  if (!props.open || !advanced.value) return null
  const options={signal,silent:true}
  const [openai,anthropic,openaiPreview,anthropicPreview]=await Promise.all([getClientProfileOptions(options),getClaudeProfileOptions(options),previewClientProfile({configuration:null},options),previewClaudeProfile(null,options)])
  return {openai:openai.globalConfiguration,anthropic:anthropic.globalConfiguration,openaiPreview:openaiPreview.userAgent,anthropicPreview:anthropicPreview.requiresClientIdentity?t('console.key.profile.follow'):anthropicPreview.effective.userAgent}
})
function copyGlobal() {
  if (!identityCatalog.value) return
  for(const provider of ['openai','anthropic'] as const) {
    const installationSeed=seed(provider)
    profiles.value={...profiles.value,[provider]:{...clone(identityCatalog.value[provider]),...(installationSeed?{installationSeed}:{})}}
  }
}
const identity = computed({get:() => Object.values(profiles.value).some(profile => !profile.inherit) ? 'independent' : 'global',set:value => {
  if(value==='independent') copyGlobal()
  else for(const provider of ['openai','anthropic']) { const value=seed(provider); if(value) profiles.value={...profiles.value,[provider]:{inherit:{installationSeed:value}}}; else {const next={...profiles.value}; delete next[provider]; profiles.value=next} }
}})
// 一个种子输入只在用户修改时显式应用到两平台；读取时不合并或覆盖已有不同种子。
const sharedSeed=computed({get:()=>seed('openai')===seed('anthropic')?seed('openai'):'',set:value=>{setSeed('openai',value);setSeed('anthropic',value)}})
const f=reactive({name,label,custom,scope,groups:groupIds,daily,weekly,conc,rpm,identity,seed:sharedSeed})
const title=computed(()=>t(createdSecret.value?'console.key.created':props.keyItem?'console.key.edit':'console.key.create'))
const errors=computed(()=>({name:error.value&&!name.value.trim()?error.value:undefined,custom:undefined,scope:undefined,daily:undefined,weekly:undefined,conc:undefined,rpm:undefined,seed:undefined}))
const done=close
function genSeed(){sharedSeed.value=crypto.randomUUID()}
</script>
<template>
  <UDialog :open="open" :title="title" size="md" @close="close">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UNotice v-if="unknown" tone="warn">{{ t(keyItem ? 'console.unknownResult' : 'console.key.createUnknown') }}</UNotice>
    <div v-if="(conflict || unknown) && keyItem" class="kf__reconcile">
      <UButton :loading="checking" @click="checkLatest">{{ t('console.group.checkLatest') }}</UButton>
      <div v-if="latest">
        <b>{{ t('console.group.latest') }}</b>
        <p>{{ latest.name }} · {{ latest.label }} · {{ formatDate(latest.updatedAt) }}</p>
        <p>{{ latest.groups.length ? latest.groups.map(group => group.name).join(', ') : t('console.key.allAccounts') }}</p>
        <p>{{ t('console.key.quota') }}: {{ formatUsd(latest.dailyLimitUsd) }} / {{ formatUsd(latest.weeklyLimitUsd) }} · {{ t('console.key.concurrency') }}: {{ latest.maxConcurrency }} · RPM: {{ latest.requestsPerMinute }}</p>
        <UNotice tone="info">{{ t('console.key.reconcileHint') }}</UNotice>
        <UButton @click="reconcile(false)">{{ t('console.group.useLatest') }}</UButton>
        <UButton @click="reconcile(true)">{{ t('console.group.keepDraft') }}</UButton>
      </div>
    </div>
    <UNotice v-if="identityError" tone="danger">{{ identityError }}</UNotice>
    <div v-if="createdSecret" class="kf__done">
      <UNotice tone="ok">{{ t('console.key.v4a99d1336f') }}</UNotice>
      <div class="kf__secret mono">{{ createdSecret }}</div>
    </div>

    <div v-else class="kf" :inert="saving || conflict || unknown">
      <UFormSection :title="t('console.key.basic')">
        <UFormGrid>
          <UField :label="t('console.guard.ruleFields.name')" required :error="errors.name"><UInput v-model="f.name" :placeholder="t('console.key.v6a00361249')" :aria-label="t('console.guard.ruleFields.name')" /></UField>
          <UField :label="t('console.key.vea73382878')"><UInput v-model="f.label" :placeholder="t('console.key.v6e8dc1b0ae')" :aria-label="t('console.key.label')" /></UField>
          <UField v-if="!keyItem" :label="t('console.key.v02a646a71c')" :hint="t('console.key.v0072cbb90e')" :error="errors.custom" span><UInput v-model="f.custom" name="client-key-custom-value" type="password" autocomplete="new-password" :placeholder="t('console.key.v47d9506855')" :aria-label="t('console.key.custom')" mono /></UField>
        </UFormGrid>
      </UFormSection>

      <UFormSection :title="t('console.key.vae72b532f4')">
        <UField :label="t('console.key.scope')" :error="errors.scope" :hint="t('console.key.v38bd99818b')">
          <USegmented v-model="f.scope" :options="[{ label: t('console.account.allAccounts'), value: 'all' }, { label: t('console.key.groupAccounts'), value: 'groups' }]" :aria-label="t('console.key.v76c81fa3e6')" />
        </UField>
        <!-- 分组按需查询；切换范围保留已选 ID，候选目录不覆盖保存草稿。 -->
        <GroupPicker v-if="f.scope === 'groups'" v-model="f.groups" :active="open" :known="latest?.groups ?? keyItem?.groups" />
      </UFormSection>

      <UFormSection :title="t('console.key.limits')" :note="t('console.key.v42a1debee2')">
        <UFormGrid>
          <UField :label="t('console.key.daily')" :error="errors.daily" :hint="t('console.key.dailyHint')"><UInput v-model="f.daily" unit="USD" unlimited-hint :aria-label="t('console.key.daily')" mono /></UField>
          <UField :label="t('console.key.weekly')" :error="errors.weekly" :hint="t('console.key.weeklyHint')"><UInput v-model="f.weekly" unit="USD" unlimited-hint :aria-label="t('console.key.weekly')" mono /></UField>
          <UField :label="t('common.v99442dfcd4')" :error="errors.conc"><UInput v-model="f.conc" unlimited-hint :aria-label="t('common.v99442dfcd4')" mono /></UField>
          <UField :label="t('console.key.vce0aa13f13')" :error="errors.rpm"><UInput v-model="f.rpm" unlimited-hint :aria-label="t('console.key.vc10809a15b')" mono /></UField>
        </UFormGrid>
      </UFormSection>

      <button type="button" class="kf__adv" :aria-expanded="advanced" @click="advanced = !advanced">
        <ChevronDown :size="14" :class="{ 'is-rot': !advanced }" />{{ t('console.key.v44455611b9') }}<span class="faint">{{ advanced ? '' : t('console.key.vd640997555', { value0: f.identity === 'global' ? t('console.key.profile.global') : t('console.key.profile.independent') }) }}</span>
      </button>
      <div v-if="advanced" class="kf__advbody">
        <UField :label="t('console.dashboard.identity')" :hint="t('console.key.v83066237ce')">
          <div class="kf__idbar">
            <USegmented v-model="f.identity" :disabled="identityLoading || !identityCatalog" :options="[{ label: t('console.key.profile.global'), value: 'global' }, { label: t('console.key.profile.independent'), value: 'independent' }]" :aria-label="t('console.dashboard.identity')" />
            <UButton v-if="f.identity === 'independent'" size="sm" variant="ghost" :disabled="identityLoading || !identityCatalog" @click="copyGlobal"><template #icon><CopyPlus :size="14" /></template>{{ t('console.key.v90c1b25afc') }}</UButton>
          </div>
        </UField>
        <KeyProfileEditor v-if="advanced && f.identity === 'independent'" v-model="profiles" :disabled="saving" />
        <div v-else class="kf__ids">
          <div class="kf__idrow"><ProviderMark provider="openai" :label="false" :size="18" /><code class="mono">{{ identityCatalog?.openaiPreview ?? '—' }}</code></div>
          <div class="kf__idrow"><ProviderMark provider="anthropic" :label="false" :size="18" /><code class="mono">{{ identityCatalog?.anthropicPreview ?? '—' }}</code></div>
        </div>
        <UField :label="t('console.key.seed')" :hint="t('console.key.v0441043275')" :error="errors.seed">
          <div class="kf__seed"><UInput v-model="f.seed" :placeholder="t('console.key.ve0907cd1e6')" :aria-label="t('console.key.seed')" mono /><UButton variant="ghost" :aria-label="t('console.key.v47b50c1438')" @click="genSeed"><Dices :size="15" /></UButton></div>
        </UField>
      </div>
    </div>

    <template #footer>
      <template v-if="createdSecret"><UButton variant="primary" @click="done">{{ t('common.vc0b3fbff51') }}</UButton></template>
      <template v-else>
        <UButton @click="close">{{ t('console.cancel') }}</UButton>
        <UButton variant="primary" :loading="saving" :disabled="conflict || unknown" @click="save">{{ keyItem ? t('console.save') : t('common.actions.create') }}</UButton>
      </template>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动；抵消弹窗正文内边距后自己留边，滚动条贴弹窗边缘 */
.kf { display: grid; gap: var(--space-5); max-height: min(560px, 68vh); overflow: auto; margin: calc(var(--space-4) * -1); padding: var(--space-4); align-content: start; }
.kf > :deep(.u-fs + .u-fs) { margin-top: 0; }
.kf__groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-2); }
.kf__groups.is-off { opacity: 0.5; }
.kf__group { display: flex; align-items: center; gap: 8px; height: var(--control-h); padding: 0 var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); font-size: var(--text-sm); cursor: pointer; }
.kf__group.is-on { border-color: var(--accent); background: var(--accent-soft); }
.kf__groups.is-off .kf__group { cursor: not-allowed; }
.kf__sw { flex: none; width: 14px; height: 14px; border-radius: 4px; background: color-mix(in srgb, var(--g) 45%, var(--surface)); }
.kf__adv { display: flex; align-items: center; gap: 6px; width: 100%; padding: 8px 0; border: 0; border-top: 1px solid var(--line); background: none; color: var(--text-2); font-weight: 550; cursor: pointer; text-align: left; }
.kf__adv .faint { font-weight: 400; font-size: var(--text-sm); }
.kf__adv .is-rot { transform: rotate(-90deg); }
.kf__advbody { display: grid; gap: var(--space-4); }
.kf__idbar { display: flex; align-items: center; justify-content: space-between; gap: var(--space-3); }
.kf__seed { display: flex; gap: 4px; }
.kf__seed :deep(.u-input) { flex: 1; }
.kf__ids { display: grid; gap: var(--space-2); }
.kf__idrow { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.kf__idrow code { word-break: break-all; color: var(--text); }
.kf__done { display: grid; gap: var(--space-3); }
.kf__secret { padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); word-break: break-all; user-select: all; }
</style>
