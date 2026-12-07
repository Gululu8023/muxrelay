<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UField, UFormGrid, UInput, UNotice, USegmented, USelect } from '@/ui'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import { useRemoteData } from '@/composables/useRemoteData'
import { getClientProfileOptions, getClaudeProfileOptions, previewClientProfile, previewClaudeProfile } from '@/api/modules/settings/profiles'
import type { ClientProfileSelection, ClaudeProfileSelection } from '@/api/modules/settings/profiles'
import type { ProviderProfiles } from '@/api/modules/keys'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = defineProps<{ disabled?: boolean, scope?: 'key' | 'global', fixedProvider?: 'openai' | 'anthropic' }>()
const profiles = defineModel<ProviderProfiles>({ required: true })
const provider = ref<'openai' | 'anthropic'>(props.fixedProvider ?? 'openai')
const { data: catalog, loading, error, refresh } = useRemoteData(async signal => {
  const kind = provider.value
  const options = { signal, silent: true }
  if (kind === 'openai') {
    const value = await getClientProfileOptions(options)
    return { global: value.globalConfiguration as unknown as Record<string, unknown>, presets: value.presets.map(preset => ({ configuration: preset.configuration as unknown as Record<string, unknown>, available: preset.automaticAvailable })), maxVersionLag: value.maxVersionLag }
  }
  const value = await getClaudeProfileOptions(options)
  return { global: value.globalConfiguration as unknown as Record<string, unknown>, presets: value.presets.map(configuration => ({ configuration: configuration as unknown as Record<string, unknown>, available: true })), maxVersionLag: 0 }
})
const inherited = computed(() => props.scope !== 'global' && (!profiles.value[provider.value] || !!profiles.value[provider.value]?.inherit))
const configuration = computed(() => {
  const value = inherited.value ? catalog.value?.global : profiles.value[provider.value] ?? (props.scope === 'global' ? catalog.value?.global : null)
  if (!value) return null
  const copy = { ...value }; delete copy.installationSeed
  return copy
})
function replace(value: Record<string, unknown> | null) {
  const next = { ...profiles.value }, previous = next[provider.value]
  const identity = (previous?.inherit as Record<string, unknown> | undefined) ?? previous
  const seed = identity?.installationSeed
  // 切换 UA 继承只改变画像；已有的平台安装种子必须保留，不能偷偷合并两个平台的种子。
  if (value) next[provider.value] = { ...value, ...(seed ? { installationSeed: seed } : {}) }
  else if (seed) next[provider.value] = { inherit: { installationSeed: seed } }
  else delete next[provider.value]
  profiles.value = next
}
const preset = computed({
  get: () => {
    const c = configuration.value
    return c?.mode === 'custom' || c?.mode === 'follow' ? String(c.mode) : String(c?.platform) + '-' + String(c?.client)
  },
  set: value => {
    const previous = configuration.value
    if (!previous) return
    if (value === 'custom') {
      replace(provider.value === 'openai' ? { mode: 'custom', userAgent: '' } : { ...previous, mode: 'custom', versionMode: 'fixed', version: null, userAgent: '' })
    } else if (value === 'follow') replace({ ...previous, mode: 'follow', versionMode: 'latest', version: null, userAgent: null })
    else {
      const found = catalog.value?.presets.find(item => item.configuration.platform + '-' + item.configuration.client === value)
      if (found) replace({ ...found.configuration })
    }
  },
})
const presetOptions = computed(() => [
  ...(catalog.value?.presets.filter(item => item.available || configuration.value?.versionMode === 'fixed' || item.configuration.platform + '-' + item.configuration.client === preset.value).map(item => ({ value: item.configuration.platform + '-' + item.configuration.client, label: String(item.configuration.platform) + ' · ' + String(item.configuration.client) })) ?? []),
  { value: 'custom', label: t('console.key.profile.custom') },
  ...(provider.value === 'anthropic' ? [{ value: 'follow', label: t('console.key.profile.follow') }] : []),
])
function setField(field: string, value: string) {
  const next = { ...configuration.value }
  next[field] = value === '' ? null : field === 'versionLag' && /^\d+$/.test(value) ? Number(value) : value
  if (provider.value === 'anthropic' && field === 'userAgent') {
    const match = /^claude-cli\/(\d+\.\d+\.\d+) \(external, (cli|vscode)\)$/.exec(value)
    next.version = match?.[1] ?? null
    next.client = match?.[2] ?? next.client
  }
  replace(next)
}
const preview = ref(''), previewError = ref(''), previewBusy = ref(false)
let controller: AbortController | undefined
watch([provider, configuration], () => { controller?.abort(); preview.value = ''; previewError.value = ''; previewBusy.value = false }, { deep: true })
onScopeDispose(() => controller?.abort())
async function showPreview() {
  if (!configuration.value || previewBusy.value) return
  controller?.abort(); controller = new AbortController()
  const signal = controller.signal
  previewBusy.value = true; previewError.value = ''
  try {
    const options = { signal, silent: true }
    if (provider.value === 'openai') {
      const value = await previewClientProfile({ configuration: inherited.value ? null : configuration.value as unknown as ClientProfileSelection }, options)
      if (signal.aborted) return
      preview.value = value.userAgent; previewError.value = value.error ?? ''
    } else {
      const value = await previewClaudeProfile(inherited.value ? null : configuration.value as unknown as ClaudeProfileSelection, options)
      if (signal.aborted) return
      preview.value = value.requiresClientIdentity ? t('console.key.profile.follow') : value.effective.userAgent
      previewError.value = value.error ?? ''
    }
  } catch (cause) { if (!signal.aborted) previewError.value = operationError(cause) }
  finally { if (!signal.aborted) previewBusy.value = false }
}

const isCli = computed(() => configuration.value?.client === 'cli'), isDesktop = computed(() => configuration.value?.client === 'desktop')
const presetBased = computed(() => !['custom','follow'].includes(String(configuration.value?.mode)))
const fixedVersion = computed(() => presetBased.value && configuration.value?.versionMode === 'fixed')
function formField(field:string) { return computed({get:() => String(configuration.value?.[field] ?? ''),set:value => setField(field,value)}) }
const entry=computed({ get: () => String(configuration.value?.cliEntry ?? 'core'), set: value => setField('cliEntry', value === 'core' ? '' : value) }),lag=formField('versionLag'),terminal=formField('terminal'),os=formField('osVersion'),ua=formField('userAgent'),versionMode=formField('versionMode'),version=formField('version'),platformField=formField('platform'),arch=formField('arch')
const policy = computed({ get:() => configuration.value?.mode === 'custom' ? 'custom' : String(configuration.value?.versionMode ?? 'latest'), set:value => { if(value === 'custom') preset.value='custom'; else if(configuration.value?.mode === 'custom') { const first=catalog.value?.presets.find(item => item.available); if(first) replace({...first.configuration}) } else setField('versionMode',value) } })
// 固定预设必须自带目录返回的真实版本；不能仅把 latest 改为 fixed 生成缺版本配置。
const openaiPolicyOptions = computed(() => [
  { label: t('console.key.v8cc4d4922b'), value: 'latest' }, { label: t('console.key.vccb2968fa4'), value: 'custom' },
  ...(configuration.value?.versionMode === 'fixed' && configuration.value.codexVersion && (configuration.value.client === 'cli' || configuration.value.desktopVersion && configuration.value.desktopBuild) ? [{ label: t('console.key.profile.fixedPreset'), value: 'fixed' }] : []),
])
// 实体表单沿用原型的自动预览；解析由后端执行，取消旧请求后才显示新配置结果。
watch([provider,configuration],() => { if(configuration.value) void showPreview() },{deep:true,immediate:true})
</script>
<template>
<div v-if="scope === 'global'" class="up-global" :inert="disabled || loading || !configuration">
    <USegmented v-if="!fixedProvider" v-model="provider" :disabled="disabled" :options="[{ value: 'openai', label: 'OpenAI' }, { value: 'anthropic', label: 'Anthropic' }]" :aria-label="t('console.key.profile.provider')" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <template v-if="provider === 'openai'">
          <SettingRow id="io-preset" :label="t('console.key.profile.preset')" :description="policy === 'custom' ? t('console.key.v593ae744bc') : undefined" :dimmed="policy === 'custom'"><USelect v-model="preset" :disabled="policy === 'custom'" :options="presetOptions" :aria-label="t('console.key.profile.preset')" /></SettingRow>
          <SettingRow id="io-entry" :label="t('console.key.profile.cliEntry')" :description="isCli ? undefined : t('console.key.v475f25040f')" :dimmed="!isCli"><USelect v-model="entry" :disabled="!isCli" :options="[{ label: t('console.key.v1a2c380dae'), value: 'core' }, { label: t('console.key.v12f9901bd5'), value: 'tui' }, { label: t('console.key.v1ee62f785d'), value: 'exec' }]" :aria-label="t('console.key.profile.cliEntry')" /></SettingRow>
          <SettingRow id="io-policy" :label="t('console.key.profile.versionMode')"><USelect v-model="policy" :options="openaiPolicyOptions" :aria-label="t('console.key.profile.versionMode')" /></SettingRow>
          <SettingRow id="io-lag" :label="t('console.key.profile.versionLag')" :description="policy === 'latest' ? t('console.key.v971bb7d0f6') : t('console.key.v31439f0dfd')" :dimmed="policy !== 'latest'"><UInput v-model="lag" align="end" placeholder="0" :disabled="policy !== 'latest'" :aria-label="t('console.key.profile.versionLag')" mono /></SettingRow>
          <SettingRow id="io-term" :label="t('console.key.profile.terminal')" :description="t('console.key.v79d859c719')"><UInput v-model="terminal" :disabled="configuration?.mode === 'custom'" class="is-wide" :aria-label="t('console.key.profile.terminal')" mono /></SettingRow>
          <SettingRow id="io-os" :label="t('console.key.profile.osVersion')" :description="isDesktop ? undefined : t('console.key.v685f6b6a64')" :dimmed="!isDesktop"><UInput v-model="os" class="is-wide" :disabled="!isDesktop" :aria-label="t('console.key.profile.osVersion')" mono /></SettingRow>
          <SettingRow id="io-ua" :label="t('console.key.vd1c5add1f2')" :description="policy === 'custom' ? t('console.key.vaf11a0044f') : t('console.key.ve74921e2c6')" :dimmed="policy !== 'custom'">
            <UInput v-model="ua" class="is-xl" :disabled="policy !== 'custom'" :aria-label="t('console.key.vd1c5add1f2')" mono />
          </SettingRow>
          <div class="up__preview"><span class="faint">{{ t('console.key.v13d61fea9f') }}</span><code class="mono">{{ preview }}</code><span class="faint">{{ previewBusy ? t('console.loading') : previewError || t('console.key.profile.serverPreview') }}</span></div>
        </template>
    <template v-else>
          <SettingRow id="ia-preset" :label="t('console.key.profile.preset')" :description="configuration?.mode === 'follow' ? t('console.key.vaeb4c7f3c5') : undefined"><USelect v-model="preset" :options="presetOptions" :aria-label="t('console.key.profile.preset')" /></SettingRow>
          <SettingRow id="ia-policy" :label="t('console.key.profile.versionMode')" :description="presetBased ? undefined : t('console.key.vf73d195e73')" :dimmed="!presetBased"><USelect v-model="versionMode" :disabled="!presetBased" :options="[{ label: t('console.key.v7ed767208b'), value: 'latest' }, { label: t('console.dashboard.healthStates.stable'), value: 'stable' }, { label: t('console.key.profile.fixed'), value: 'fixed' }]" :aria-label="t('console.key.profile.versionMode')" /></SettingRow>
          <SettingRow id="ia-ver" :label="t('console.portal.version')" :description="presetBased && versionMode === 'fixed' ? undefined : t('console.key.ve65def7766')" :dimmed="!(presetBased && versionMode === 'fixed')"><UInput v-model="version" align="end" placeholder="2.1.4" :disabled="!(presetBased && versionMode === 'fixed')" :aria-label="t('console.portal.version')" mono /></SettingRow>
          <SettingRow id="ia-platform" :label="t('console.key.profile.platform')" :description="configuration?.mode === 'custom' ? undefined : t('console.key.v53e18e933c')" :dimmed="configuration?.mode !== 'custom'"><USelect v-model="platformField" :disabled="configuration?.mode !== 'custom'" :options="[{ label: 'macOS', value: 'macos' }, { label: 'Linux', value: 'linux' }, { label: 'Windows', value: 'windows' }]" :aria-label="t('console.key.profile.platform')" /></SettingRow>
          <SettingRow id="ia-arch" :label="t('console.key.profile.arch')" :description="configuration?.mode === 'custom' ? undefined : t('console.key.v53e18e933c')" :dimmed="configuration?.mode !== 'custom'"><USelect v-model="arch" :disabled="configuration?.mode !== 'custom'" :options="[{ label: 'arm64', value: 'arm64' }, { label: 'x64', value: 'x64' }]" :aria-label="t('console.key.profile.arch')" /></SettingRow>
          <SettingRow id="ia-ua" label="User-Agent" :description="configuration?.mode === 'custom' ? t('console.key.v760ce40ba2') : t('console.key.v53e18e933c')" :dimmed="configuration?.mode !== 'custom'">
            <UInput v-model="ua" class="is-xl" :disabled="configuration?.mode !== 'custom'" aria-label="User-Agent" mono />
          </SettingRow>
          <div class="up__preview"><span class="faint">{{ t('console.key.v13d61fea9f') }}</span><code class="mono">{{ previewError || preview }}</code></div>
        </template>
  </div>

  <div v-else class="idf" :inert="disabled || loading || !configuration">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <USegmented v-model="provider" size="sm" :aria-label="t('console.key.vdac428ab1a')" :options="[{ label: 'OpenAI', value: 'openai' }, { label: 'Anthropic', value: 'anthropic' }]">
      <template #icon="{ option }"><ProviderMark :provider="option.value" :label="false" :size="16" /></template>
    </USegmented>

    <UFormGrid v-if="provider === 'openai'">
      <UField :label="t('console.key.profile.preset')"><USelect v-model="preset" :disabled="configuration?.mode === 'custom'" :options="presetOptions" :aria-label="t('console.key.v86e55a55e1')" /></UField>
      <UField :label="t('console.key.profile.cliEntry')" :hint="t('console.key.v475f25040f')"><USelect v-model="entry" :disabled="!isCli" :options="[{ label: t('console.key.v1a2c380dae'), value: 'core' }, { label: t('console.key.v12f9901bd5'), value: 'tui' }, { label: t('console.key.v1ee62f785d'), value: 'exec' }]" :aria-label="t('console.key.profile.cliEntry')" /></UField>
      <UField :label="t('console.key.profile.versionMode')"><USelect v-model="policy" :options="openaiPolicyOptions" :aria-label="t('console.key.vdb0b9c8206')" /></UField>
      <UField :label="t('console.key.profile.versionLag')" :hint="t('console.key.v7da0ed2f9c')"><UInput v-model="lag" placeholder="0" :disabled="configuration?.mode === 'custom' || configuration?.versionMode !== 'latest'" :aria-label="t('console.key.profile.versionLag')" mono /></UField>
      <UField :label="t('console.key.profile.terminal')"><UInput v-model="terminal" :placeholder="t('console.key.v79d859c719')" :aria-label="t('console.key.profile.terminal')" mono /></UField>
      <UField :label="t('console.key.profile.osVersion')" :hint="t('console.key.v685f6b6a64')"><UInput v-model="os" :disabled="!isDesktop" :aria-label="t('console.key.profile.osVersion')" mono /></UField>
      <UField :label="t('console.key.vd1c5add1f2')" :hint="t('console.key.vfb58a0e8c0')" span><UInput v-model="ua" :disabled="configuration?.mode !== 'custom'" :aria-label="t('console.key.vd1c5add1f2')" mono /></UField>
    </UFormGrid>

    <UFormGrid v-else>
      <UField :label="t('console.key.profile.preset')" :hint="t('console.key.v6be150a4ef')"><USelect v-model="preset" :options="presetOptions" :aria-label="t('console.key.v77e64ca43b')" /></UField>
      <UField :label="t('console.key.profile.versionMode')" :hint="t('console.key.vf73d195e73')"><USelect v-model="versionMode" :disabled="!presetBased" :options="[{ label: t('console.key.v7ed767208b'), value: 'latest' }, { label: t('console.dashboard.healthStates.stable'), value: 'stable' }, { label: t('console.key.profile.fixed'), value: 'fixed' }]" :aria-label="t('console.key.vaa1769b4f1')" /></UField>
      <UField :label="t('console.portal.version')" :hint="t('console.key.ve65def7766')"><UInput v-model="version" placeholder="2.1.4" :disabled="!fixedVersion" :aria-label="t('console.portal.version')" mono /></UField>
      <UField :label="t('console.key.profile.platform')" :hint="t('console.key.v53e18e933c')"><USelect v-model="platformField" :disabled="configuration?.mode !== 'custom'" :options="[{ label: 'macOS', value: 'macos' }, { label: 'Linux', value: 'linux' }, { label: 'Windows', value: 'windows' }]" :aria-label="t('console.key.profile.platform')" /></UField>
      <UField :label="t('console.key.profile.arch')" :hint="t('console.key.v53e18e933c')"><USelect v-model="arch" :disabled="configuration?.mode !== 'custom'" :options="[{ label: 'arm64', value: 'arm64' }, { label: 'x64', value: 'x64' }]" :aria-label="t('console.key.profile.arch')" /></UField>
      <UField label="User-Agent" :hint="t('console.key.vd08fbca608')" span><UInput v-model="ua" :disabled="configuration?.mode !== 'custom'" aria-label="User-Agent" mono /></UField>
    </UFormGrid>

    <div class="idf__preview">
      <ProviderMark :provider="provider" :label="false" :size="18" />
      <code class="mono">{{ previewError || preview || '—' }}</code>
    </div>
  </div>

</template>
<style scoped>
.kp { display: grid; gap: 12px; padding: var(--space-3); }
.kp pre { white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-xs); }

.up__preview { margin: var(--space-3) var(--pad-card) var(--pad-card); display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: var(--space-3); padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.up__preview code { word-break: break-all; color: var(--text); }
</style>

<style scoped>
.idf { display: grid; gap: var(--space-3); }
.idf__preview { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.idf__preview code { word-break: break-all; color: var(--text); }
</style>
