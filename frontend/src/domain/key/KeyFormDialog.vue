<script setup lang="ts">
import { ChevronDown, CopyPlus, Dices } from '@lucide/vue'
import { computed, reactive, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import { getClientProfileOptions, getClaudeProfileOptions, previewClientProfile, previewClaudeProfile, previewUserAgent } from '@/api/modules/settings/profiles'
import type { ClientProfilePreview, ClaudeProfilePreview } from '@/api/modules/settings/profiles'
import KeyProfileEditor from './KeyProfileEditor.vue'
import { effectiveProfile, effectiveProfiles, identityProviders, profileConflict, retainCustomDraft } from './profileMerge'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { configObject, mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
import type { ApiKey, KeyWrite, ProviderProfiles } from '@/api/modules/keys'
import { createApiKey, getApiKey, updateApiKey } from '@/api/modules/keys'
import { ApiError } from '@/api/request'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = defineProps<{ open: boolean, keyItem: ApiKey | null }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const toast = useToast()
const name = ref(''), label = ref(''), custom = ref(''), daily = ref(''), weekly = ref(''), thirtyDay = ref(''), lifetime = ref(''), conc = ref(''), rpm = ref('')
const scope = ref('all'), groupIds = ref<string[]>([]), profiles = ref<ProviderProfiles>({})
const advanced = ref(false), section = ref('basic')
const baseline = ref<ApiKey | null>(null), latest = ref<ApiKey | null>(null)
const error = ref(''), saving = ref(false), checking = ref(false), conflict = ref(false), unknown = ref(false), createdSecret = ref('')
let controller = new AbortController()
function clone<T>(value: T): T { return JSON.parse(JSON.stringify(value)) as T }
function fill(item: ApiKey | null, values = item ? savedConfig(item) : null) {
  baseline.value = item
  name.value = values?.name ?? ''; label.value = values?.label ?? ''; custom.value = ''
  daily.value = values?.dailyLimitUsd ?? ''
  weekly.value = values?.weeklyLimitUsd ?? ''
  thirtyDay.value = values?.thirtyDayLimitUsd ?? ''
  lifetime.value = values?.lifetimeLimitUsd ?? ''
  conc.value = String(values?.maxConcurrency ?? ''); rpm.value = String(values?.requestsPerMinute ?? '')
  groupIds.value = values?.groupIds ?? []; scope.value = groupIds.value.length ? 'groups' : 'all'
  profiles.value = values ? profileOverrides(values.configuration) : {}
}
watch([() => props.open, () => props.keyItem?.id], ([open]) => {
  controller.abort(); controller = new AbortController()
  createdSecret.value = ''; custom.value = ''; saving.value = false; checking.value = false
  if (open) {
    fill(props.keyItem && clone(props.keyItem)); section.value = 'basic'; error.value = ''; conflict.value = false; unknown.value = false
    latest.value = null; advanced.value = false
  }
}, { immediate: true })
onScopeDispose(() => { controller.abort(); custom.value = ''; createdSecret.value = '' })
function close() { if (!saving.value) { controller.abort(); emit('close') } }
function inheritedFields(profile?: Record<string, unknown>) {
  return profile && Object.keys(profile).length === 1 && configObject(profile.inherit) ? profile.inherit : null
}
function seed(provider: string, source = profiles.value) {
  const profile = source[provider], identity = inheritedFields(profile) ?? profile
  return typeof identity?.installationSeed === 'string' ? identity.installationSeed : ''
}
function setSeed(provider: string, value: string) {
  const next = clone(profiles.value), current = next[provider] ?? { inherit: {} }
  const inherit = inheritedFields(current), fields = inherit ?? current
  if (value) fields.installationSeed = value
  else delete fields.installationSeed
  if (inherit && !Object.keys(inherit).length) delete next[provider]
  else next[provider] = current
  profiles.value = next
}
// 继承与独立画像的种子在请求中的路径不同。单独核对可保留其他人对画像或种子的独立修改。
type Identity = { profile: Record<string, unknown> | null, installationSeed: string }
function identities(source: ProviderProfiles) {
  const result: Record<string, Identity> = {}
  for (const provider of new Set(['openai', 'anthropic', ...Object.keys(source)])) {
    const value = source[provider], inherit = inheritedFields(value)
    // 继承配置可能含平台自己的覆盖字段，拆分种子时保留这些字段及其原始层级。
    let profile: Identity['profile'] = null
    if (inherit) {
      const { installationSeed: _seed, ...fields } = inherit
      if (Object.keys(fields).length) profile = { inherit: fields }
    } else if (value) {
      profile = effectiveProfile(provider, value)
      delete profile.installationSeed
    }
    result[provider] = { profile, installationSeed: seed(provider, source).toLowerCase() }
  }
  return result
}
function profileOverrides(values: Record<string, Identity>) {
  const result: ProviderProfiles = {}
  for (const [provider, { profile, installationSeed }] of Object.entries(values)) {
    const inherit = inheritedFields(profile ?? undefined)
    if (inherit) result[provider] = { inherit: { ...inherit, ...(installationSeed ? { installationSeed } : {}) } }
    else if (profile) result[provider] = { ...profile, ...(installationSeed ? { installationSeed } : {}) }
    else if (installationSeed) result[provider] = { inherit: { installationSeed } }
  }
  return result
}
// 金额最多有十位小数，转成 Number 比较会吞掉高精度的有效改动。
function amount(value: string) {
  const [whole = '', fraction = ''] = value.trim().split('.')
  return [whole.replace(/^0+(?=\d)/, ''), fraction.replace(/0+$/, '')].filter(Boolean).join('.') || '0'
}
function keyValues(): KeyWrite {
  return {
    name: name.value.trim(), label: label.value.trim() || null, groupIds: scope.value === 'all' ? [] : [...groupIds.value],
    maxConcurrency: Number(conc.value || '0'), requestsPerMinute: Number(rpm.value || '0'),
    dailyLimitUsd: daily.value.trim() || '0',
    weeklyLimitUsd: weekly.value.trim() || '0',
    thirtyDayLimitUsd: thirtyDay.value.trim() || '0',
    lifetimeLimitUsd: lifetime.value.trim() || '0',
  }
}
function configuration({ name, label, groupIds, maxConcurrency, requestsPerMinute, dailyLimitUsd, weeklyLimitUsd, thirtyDayLimitUsd, lifetimeLimitUsd }: KeyWrite, source: ProviderProfiles) {
  return {
    name: name.trim(), label: label?.trim() || null, groupIds: [...groupIds].sort(), maxConcurrency, requestsPerMinute,
    dailyLimitUsd: amount(dailyLimitUsd), weeklyLimitUsd: amount(weeklyLimitUsd), thirtyDayLimitUsd: amount(thirtyDayLimitUsd),
    lifetimeLimitUsd: amount(lifetimeLimitUsd), configuration: identities(source),
  }
}
function savedConfig(item: ApiKey) {
  return configuration({ ...item, groupIds: item.groups.map(group => group.id) }, item.providerRequestProfileOverrides)
}
const original = computed(() => baseline.value && savedConfig(baseline.value))
const draft = computed(() => configuration(keyValues(), profiles.value))
const latestConfig = computed(() => latest.value && savedConfig(latest.value))
const mode = (profile: Identity['profile']) => profile && !profile.inherit ? profile.mode ?? 'preset' : 'inherit'
// 安装种子仍按独立字段合并，切换继承或整份保留 UA 不能覆盖另一端更新的种子。
const atomicFields = identityProviders.map(provider => 'configuration.' + provider + '.profile')
const identityConflict = computed(() => identityProviders.some(provider => profileConflict(
  original.value?.configuration[provider]?.profile, draft.value.configuration[provider]?.profile, latestConfig.value?.configuration[provider]?.profile)))
// 对比表回传：已没有待取舍的差异（修改已生效或与最新值相同）时，底栏只给一个完成按钮
const resolved = ref(false)
const merged = computed(() => {
  if (!original.value || !latestConfig.value) return null
  const result = mergeConfig(original.value, draft.value, latestConfig.value, atomicFields)
  return sameConfig(result, latestConfig.value) ? null : result
})
function view({ configuration, ...fields }: ReturnType<typeof savedConfig>) {
  const entries = Object.entries(configuration)
  const { openai, anthropic, ...other } = Object.fromEntries(entries.map(([provider, { profile }]) =>
    [provider, { ...profile, mode: mode(profile) }]))
  const installationSeed = Object.fromEntries(entries.map(([provider, value]) => [provider, value.installationSeed]))
  return { ...fields, openai, anthropic, configuration: other, installationSeed }
}
const knownGroups = computed(() => [...(latest.value?.groups ?? []), ...(baseline.value?.groups ?? [])])
// 分组选择器回传的已选分组：新选的分组可能不在最新版本或原密钥里，对比时也要显示名称与颜色
const pickedGroups = ref<Array<{ id: string, name: string, color?: string }>>([])
function compareItem([field]: string[], value: unknown) {
  if (field !== 'groupIds' || typeof value !== 'string') return
  const group = [...knownGroups.value, ...pickedGroups.value].find(entry => entry.id === value)
  return { label: group?.name ?? value, color: group?.color }
}
function format(path: string[], value: unknown) {
  const field = path[0]!
  if (field === 'groupIds' && Array.isArray(value) && !value.length) return t('console.key.allAccounts')
  if (['dailyLimitUsd', 'weeklyLimitUsd', 'thirtyDayLimitUsd', 'lifetimeLimitUsd', 'maxConcurrency', 'requestsPerMinute'].includes(field) && String(value) === '0') return t('console.unlimited')
  if (path.at(-1) === 'mode' && value === 'inherit') return t('console.key.bulk.inherit')
  if (['name', 'label'].includes(field) && typeof value === 'string') return value
}
const compareLabels = computed(() => ({ name: t('console.guard.ruleFields.name'), label: t('console.key.label'), groupIds: t('console.key.scope'), dailyLimitUsd: t('console.key.daily'), weeklyLimitUsd: t('console.key.weekly'), thirtyDayLimitUsd: t('console.key.thirtyDay'), lifetimeLimitUsd: t('console.key.lifetime'), maxConcurrency: t('console.key.concurrency'), requestsPerMinute: 'RPM' }))
const conflictView = computed(() => (conflict.value || unknown.value) && !!props.keyItem)
async function checkLatest() {
  if (!props.keyItem || checking.value) return
  const signal = controller.signal
  checking.value = true; error.value = ''; latest.value = null
  try {
    const result = await getApiKey(props.keyItem.id, { signal, silent: true })
    if (signal.aborted) return
    latest.value = result
    return result
  }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) checking.value = false }
}
function rebase(version: ApiKey, values: ReturnType<typeof savedConfig>) {
  // 保留编辑器撤销自定义 UA 所需的配套头，不把它们写回实际提交快照。
  const retained = clone(values)
  retainCustomDraft(retained.configuration.openai?.profile, profiles.value.openai)
  fill(version, retained); latest.value = null
}
function reconcile(keep: boolean) {
  if (!latest.value || saving.value || checking.value || error.value) return
  if (!keep) { emit('saved'); close(); return }
  if (!merged.value) return
  rebase(latest.value, merged.value)
  error.value = ''; conflict.value = false; unknown.value = false
  void save(true)
}
function invalid(message: string, tab: string) { error.value = t(message); section.value = tab; return false }
function validate() {
  if (!name.value.trim()) return invalid('console.key.nameRequired', 'basic')
  if (custom.value && !/^[\x21-\x7E]+$/.test(custom.value)) return invalid('console.key.customInvalid', 'basic')
  if ([daily.value, weekly.value, thirtyDay.value, lifetime.value].some(value => value.trim() && !/^\d{1,10}(\.\d{1,10})?$/.test(value.trim()))) return invalid('console.key.amountInvalid', 'limits')
  if ([conc.value, rpm.value].some(value => value.trim() && (!/^\d+$/.test(value.trim()) || !Number.isSafeInteger(Number(value))))) return invalid('console.key.integerInvalid', 'limits')
  if (scope.value === 'groups' && !groupIds.value.length) return invalid('console.key.groupsRequired', 'scope')
  if (['openai', 'anthropic'].some(provider => seed(provider) && !/^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(seed(provider)))) return invalid('console.key.seedInvalid', 'advanced')
  return true
}
async function save(confirmed = false) {
  if (saving.value || conflict.value || unknown.value || !validate()) return
  const signal = controller.signal, current = baseline.value
  saving.value = true; error.value = ''
  try {
    if (current) {
      const saved = await updateWithMerge({
        signal, confirmed, current, draft: draft.value, config: savedConfig, atomicFields, read: checkLatest, rebase,
        update: (version, { configuration, ...values }) => {
          const previous = identities(version.providerRequestProfileOverrides), overrides = profileOverrides(configuration)
          const changes: Record<string, Record<string, unknown> | null> = {}
          // 按本次提交的版本生成补丁。省略未改的平台，只有明确移除覆盖时才提交 null。
          for (const provider of new Set([...Object.keys(previous), ...Object.keys(configuration)])) {
            if (!sameConfig(previous[provider], configuration[provider])) changes[provider] = overrides[provider] ?? null
          }
          return updateApiKey({ ...values, id: version.id, expectedUpdatedAt: version.updatedAt, providerRequestProfileOverrides: changes }, { signal, silent: true })
        },
      })
      if (signal.aborted) return
      if (!saved) { conflict.value = true; return }
      toast.push(t('console.saved'), 'success'); emit('saved'); emit('close')
    } else {
      const values = keyValues()
      const overrides = clone(effectiveProfiles(profiles.value))
      const result = await createApiKey({ ...values, customKey: custom.value || undefined, providerRequestProfileOverrides: overrides }, { signal, silent: true })
      if (signal.aborted) return
      custom.value = ''; createdSecret.value = result.plaintextKey; emit('saved')
    }
  } catch (cause) {
    if (signal.aborted || (cause instanceof ApiError && cause.kind === 'cancelled')) return
    if (current && cause instanceof ApiError && cause.status === 409 && cause.code === 40903) {
      invalid('console.key.duplicateName', 'basic')
      return
    }
    conflict.value = !!current && cause instanceof ApiError && cause.status === 409
    unknown.value = !(cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
    if (conflictView.value) void checkLatest()
    else error.value = operationError(cause)
  } finally { if (!signal.aborted) saving.value = false }
}

const { data: identityCatalog, loading: identityLoading, error: identityError } = useRemoteData(async signal => {
  if (!props.open || !advanced.value) return null
  const options={signal,silent:true}
  const [openai,anthropic,openaiPreview,anthropicPreview]=await Promise.all([getClientProfileOptions(options),getClaudeProfileOptions(options),previewClientProfile({configuration:null},options),previewClaudeProfile(null,options)])
  return {openai:openai.globalConfiguration,anthropic:anthropic.globalConfiguration,openaiPreview,anthropicPreview}
})
function previewText(value: ClientProfilePreview | ClaudeProfilePreview | undefined) {
  if (!value) return '—'
  return [previewUserAgent(value) ?? t('console.key.profile.follow'), value.error].filter(Boolean).join(' · ')
}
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
const f=reactive({name,label,custom,scope,groups:groupIds,daily,weekly,thirtyDay,lifetime,conc,rpm,identity,seed:sharedSeed})
const title=computed(()=>t(createdSecret.value?'console.key.created':props.keyItem?'console.key.edit':'console.key.create'))
const errors=computed(()=>({name:error.value&&!name.value.trim()?error.value:undefined,custom:undefined,scope:undefined,daily:undefined,weekly:undefined,thirtyDay:undefined,lifetime:undefined,conc:undefined,rpm:undefined,seed:undefined}))
const done=close
function genSeed(){sharedSeed.value=crypto.randomUUID()}
</script>
<template>
  <UDialog :open="open" :title="title" size="md" @close="close">
    <UNotice v-if="error && !conflictView" tone="danger">{{ error }}</UNotice>
    <UNotice v-if="unknown && !keyItem" tone="warn">{{ t('console.key.createUnknown') }}</UNotice>
    <ReconcilePanel v-if="conflictView" :notice="resolved ? undefined : t(conflict ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice')" :loading="checking" :error="error" :updated-at="latest?.updatedAt" @retry="checkLatest">
      <ConfigComparison v-if="original && latestConfig" v-model:resolved="resolved" keep-hint :baseline="view(original)" :before="view(draft)" :after="view(latestConfig)" :atomic-fields="identityProviders" :labels="compareLabels" :format="format" :item="compareItem" caption="" />
      <p v-if="latestConfig && identityConflict" class="faint">{{ t('console.settings.reconcileProfileHint') }}</p>
    </ReconcilePanel>
    <UNotice v-if="identityError && !conflictView" tone="danger">{{ identityError }}</UNotice>
    <div v-if="createdSecret" class="kf__done">
      <UNotice tone="ok">{{ t('console.key.v4a99d1336f') }}</UNotice>
      <div class="kf__secret mono">{{ createdSecret }}</div>
    </div>

    <div v-else v-show="!conflictView" class="kf" :inert="saving || conflict || unknown">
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
        <GroupPicker v-if="f.scope === 'groups'" v-model="f.groups" v-model:picked="pickedGroups" :active="open" :known="knownGroups" />
      </UFormSection>

      <UFormSection :title="t('console.key.limits')" :note="t('console.key.v42a1debee2')">
        <UFormGrid>
          <UField :label="t('console.key.daily')" :error="errors.daily" :hint="t('console.key.dailyHint')"><UInput v-model="f.daily" unit="USD" unlimited-hint :aria-label="t('console.key.daily')" mono /></UField>
          <UField :label="t('console.key.weekly')" :error="errors.weekly" :hint="t('console.key.weeklyHint')"><UInput v-model="f.weekly" unit="USD" unlimited-hint :aria-label="t('console.key.weekly')" mono /></UField>
          <UField :label="t('console.key.thirtyDay')" :error="errors.thirtyDay" :hint="t('console.key.thirtyDayHint')"><UInput v-model="f.thirtyDay" unit="USD" unlimited-hint :aria-label="t('console.key.thirtyDay')" mono /></UField>
          <UField :label="t('console.key.lifetime')" :error="errors.lifetime" :hint="t('console.key.lifetimeHint')"><UInput v-model="f.lifetime" unit="USD" unlimited-hint :aria-label="t('console.key.lifetime')" mono /></UField>
          <UField :label="t('common.v99442dfcd4')" :error="errors.conc"><UInput v-model="f.conc" unlimited-hint :aria-label="t('common.v99442dfcd4')" mono /></UField>
          <UField :label="t('console.key.vce0aa13f13')" :error="errors.rpm"><UInput v-model="f.rpm" unlimited-hint :aria-label="t('console.key.vc10809a15b')" mono /></UField>
        </UFormGrid>
      </UFormSection>

      <section class="kf__advsec">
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
            <div class="kf__idrow"><ProviderMark provider="openai" :label="false" :size="18" /><code class="mono">{{ previewText(identityCatalog?.openaiPreview) }}</code></div>
            <div class="kf__idrow"><ProviderMark provider="anthropic" :label="false" :size="18" /><code class="mono">{{ previewText(identityCatalog?.anthropicPreview) }}</code></div>
          </div>
          <UField :label="t('console.key.seed')" :hint="t('console.key.v0441043275')" :error="errors.seed">
            <div class="kf__seed"><UInput v-model="f.seed" :placeholder="t('console.key.ve0907cd1e6')" :aria-label="t('console.key.seed')" mono /><UButton variant="ghost" :aria-label="t('console.key.v47b50c1438')" @click="genSeed"><Dices :size="15" /></UButton></div>
          </UField>
        </div>
      </section>
    </div>

    <template #footer>
      <template v-if="createdSecret"><UButton variant="primary" @click="done">{{ t('common.vc0b3fbff51') }}</UButton></template>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <template v-else-if="conflictView">
        <UButton v-if="resolved" variant="primary" :disabled="!latest || checking || !!error" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else><UButton :disabled="!latest || checking || !!error" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton>
        <UButton variant="primary" :disabled="!merged || checking || !!error" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
      </template>
      <template v-else>
        <UButton @click="close">{{ t('console.cancel') }}</UButton>
        <UButton variant="primary" :loading="saving" :disabled="conflict || unknown" @click="save()">{{ keyItem ? t('console.save') : t('common.actions.create') }}</UButton>
      </template>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动；抵消弹窗正文内边距后自己留边，滚动条贴弹窗边缘 */
.kf { display: grid; gap: var(--space-5); max-height: min(560px, 68vh); overflow: auto; margin: calc(var(--space-4) * -1); padding: var(--space-4); align-content: start; }
.kf__groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-2); }
.kf__groups.is-off { opacity: 0.5; }
.kf__group { display: flex; align-items: center; gap: 8px; height: var(--control-h); padding: 0 var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); font-size: var(--text-sm); cursor: pointer; }
.kf__group.is-on { border-color: var(--accent); background: var(--accent-soft); }
.kf__groups.is-off .kf__group { cursor: not-allowed; }
.kf__sw { flex: none; width: 14px; height: 14px; border-radius: 4px; background: color-mix(in srgb, var(--g) 45%, var(--surface)); }
/* 与 UFormSection 的分区间距一致：分割线下 space-4，标题与内容间 space-3 */
.kf__advsec { display: grid; gap: var(--space-3); padding-top: var(--space-4); border-top: 1px solid var(--line); }
.kf__adv { display: flex; align-items: baseline; gap: 6px; width: 100%; padding: 0; border: 0; background: none; color: var(--text); font-size: var(--fs-section); font-weight: var(--fw-title); cursor: pointer; text-align: left; }
.kf__adv svg { align-self: center; }
.kf__adv .faint { margin-left: 2px; font-weight: 400; font-size: var(--fs-hint); color: var(--text-3); }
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
