<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UField, UFormGrid, UInput, UNotice, USegmented, USelect } from '@/ui'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import { useRemoteData } from '@/composables/useRemoteData'
import { getClientProfileOptions, getClaudeProfileOptions, previewClientProfile, previewClaudeProfile, previewUserAgent } from '@/api/modules/settings/profiles'
import type { ClientProfileSelection, ClaudeProfileSelection } from '@/api/modules/settings/profiles'
import type { ProviderProfiles } from '@/api/modules/keys'
import { codexAgentVersion, effectiveProfile } from './profileMerge'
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
    return { global: value.globalConfiguration as unknown as Record<string, unknown>, presets: value.presets.map(preset => ({ configuration: preset.configuration as unknown as Record<string, unknown>, available: preset.automaticAvailable, defaultArch: preset.defaults.arch })), maxVersionLag: value.maxVersionLag }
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
  const seed = props.scope === 'global' ? undefined : identity?.installationSeed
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
    if (!previous || value === preset.value) return
    if (value === 'custom') {
      replace(provider.value === 'openai' ? { mode: 'custom', userAgent: '' } : { ...previous, mode: 'custom', versionMode: 'fixed', version: null, userAgent: '' })
    } else if (value === 'follow') {
      // Codex 跟随请求只接收模式和 Key 的安装种子，不能沿用预设版本或自定义 UA。
      replace(provider.value === 'openai' ? { mode: 'follow' } : { mode: 'follow', client: previous.client, platform: previous.platform, arch: previous.arch, versionMode: 'latest' })
    } else {
      const found = catalog.value?.presets.find(item => item.available && item.configuration.platform + '-' + item.configuration.client === value)
      if (found) replace({ ...found.configuration })
    }
  },
})
const presetOptions = computed(() => [
  ...(catalog.value?.presets.filter(item => item.available || item.configuration.platform + '-' + item.configuration.client === preset.value).map(item => ({ value: item.configuration.platform + '-' + item.configuration.client, label: String(item.configuration.platform) + ' · ' + String(item.configuration.client) })) ?? []),
  { value: 'custom', label: t('console.key.profile.custom') },
  { value: 'follow', label: t('console.key.profile.follow') },
])
const claudeAgent = /^claude-cli\/(\d+\.\d+\.\d+) \(external, (cli|vscode)\)$/
function setField(field: string, value: string) {
  if (configuration.value?.mode === 'follow') return
  const next = { ...configuration.value }
  next[field] = value === '' ? null : field === 'versionLag' && /^\d+$/.test(value) ? Number(value) : value
  if (provider.value === 'openai') {
    // 最新版由服务端解析，不能携带固定版本号；零滞后和留空均须省略该字段。
    if (field === 'versionMode' && value === 'latest') {
      delete next.codexVersion; delete next.desktopVersion; delete next.desktopBuild
    }
    if (field === 'versionLag' && (next.versionLag === null || next.versionLag === 0)) delete next.versionLag
  } else if (field === 'userAgent') {
    const match = claudeAgent.exec(value)
    next.versionMode = 'fixed'
    next.version = match?.[1] ?? null
    next.client = match?.[2] ?? next.client
  } else if (field === 'versionMode' && value !== 'fixed') next.version = null
  replace(next)
}
const preview = ref(''), previewError = ref(''), previewBusy = ref(false)
const previewText = computed(() => [preview.value, previewError.value].filter(Boolean).join(' · '))
const claudeVersion = (value: unknown) => typeof value === 'string' && /^\d+\.\d+\.\d+$/.test(value) && value.split('.').every(part => Number(part) < 1000000)
function coreVersion(value: unknown) {
  if (typeof value !== 'string' || value.length > 64) return false
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/.exec(value)
  // Rust SemVer 将主、次、补丁版本解析为 u64。纯数字预发布标识不能含前导零，构建号不受此限。
  return !!match && match.slice(1, 4).every(part => BigInt(part) <= 18446744073709551615n)
    && !match[4]?.split('.').some(part => /^0\d+$/.test(part))
}
const headerText = (value: unknown, max: number) => typeof value === 'string' && value.length <= max && value.trim() === value && /^[\x20-\x7e]+$/.test(value)
// 只拦截编辑中的无效输入。已识别的 Codex UA 自带版本，其他前缀可使用原配置的配套头。
function previewIssue(kind: string, value: Record<string, unknown>) {
  if (value.mode === 'follow') return ''
  if (kind === 'anthropic') {
    if (value.mode === 'custom') {
      const match = claudeAgent.exec(String(value.userAgent))
      if (!match || !claudeVersion(match[1]) || match[1] !== value.version || match[2] !== value.client) return t('console.key.v760ce40ba2')
    } else if (value.versionMode === 'fixed' && !claudeVersion(value.version)) return t('console.key.profile.fixedRequired')
    return ''
  }
  if (value.mode === 'custom') {
    if (!headerText(value.userAgent, 4096)) return t('console.key.profile.agentRequired')
    const version = codexAgentVersion(value.userAgent)
    if (version === undefined) {
      if (!headerText(value.originator, 128) || !coreVersion(value.codexVersion)) return t('console.key.profile.companionRequired')
    } else {
      const agent = String(value.userAgent)
      const suffix = /^ \((?:codex-tui|codex_exec); (.*)\)$/.exec(agent.slice(agent.lastIndexOf(' (')))
      if (!coreVersion(version) || (suffix && suffix[1] !== version)) return t('console.key.profile.agentVersion')
    }
    return ''
  }
  if (value.versionMode === 'fixed' && (!coreVersion(value.codexVersion) || (value.client === 'desktop' && (!value.desktopVersion || !value.desktopBuild)))) return t('console.key.profile.fixedRequired')
  const max = catalog.value?.maxVersionLag
  if (value.versionLag != null && max !== undefined && (!Number.isInteger(value.versionLag) || Number(value.versionLag) < 1 || Number(value.versionLag) > max)) return t('console.key.profile.maxLag', { count: max })
  if ([value.terminal, value.osVersion].some(field => field != null && (!headerText(field, 128) || /[();\\]/.test(String(field))))) return t('console.key.profile.presetInvalid')
  return ''
}
async function showPreview(kind: string, value: Record<string, unknown> | null, signal: AbortSignal) {
  try {
    const options = { signal, silent: true }
    const result = kind === 'openai'
      ? await previewClientProfile({ configuration: value as unknown as ClientProfileSelection | null }, options)
      : await previewClaudeProfile(value as unknown as ClaudeProfileSelection | null, options)
    if (signal.aborted) return
    preview.value = previewUserAgent(result) ?? t('console.key.profile.follow')
    previewError.value = result.error ?? ''
  } catch (cause) { if (!signal.aborted) previewError.value = operationError(cause) }
  finally { if (!signal.aborted) previewBusy.value = false }
}

const followsRequest = computed(() => configuration.value?.mode === 'follow')
const isCli = computed(() => configuration.value?.client === 'cli'), isDesktop = computed(() => configuration.value?.client === 'desktop')
const presetBased = computed(() => !['custom','follow'].includes(String(configuration.value?.mode)))
const fixedVersion = computed(() => presetBased.value && configuration.value?.versionMode === 'fixed')
function formField(field:string) { return computed({get:() => String(configuration.value?.[field] ?? ''),set:value => setField(field,value)}) }
const entry=computed({ get: () => String(configuration.value?.cliEntry ?? 'core'), set: value => setField('cliEntry', value === 'core' ? '' : value) }),lag=formField('versionLag'),terminal=formField('terminal'),os=formField('osVersion'),ua=formField('userAgent'),versionMode=formField('versionMode'),version=formField('version'),platformField=formField('platform'),arch=formField('arch')
const policy = computed({
  get: () => presetBased.value ? String(configuration.value?.versionMode ?? 'latest') : preset.value,
  set: value => {
    if (followsRequest.value || value === policy.value) return
    if (value === 'custom') preset.value = 'custom'
    else if (configuration.value?.mode === 'custom') {
      const first = catalog.value?.presets.find(item => item.available)
      if (first) replace({ ...first.configuration })
    } else setField('versionMode', value)
  },
})
// automaticAvailable 只反映目录默认架构，已有的其他架构仍交给服务端预览判定。
const canFollowLatest = computed(() => policy.value === 'latest' || catalog.value?.presets.some(item => {
  if (policy.value === 'custom') return item.available
  if (item.configuration.platform + '-' + item.configuration.client !== preset.value) return false
  return item.available || ('defaultArch' in item && !!configuration.value?.arch && configuration.value.arch !== item.defaultArch)
}))
// 固定预设必须自带目录返回的真实版本；不能仅把 latest 改为 fixed 生成缺版本配置。
const openaiPolicyOptions = computed(() => followsRequest.value ? [{ label: t('console.key.profile.follow'), value: 'follow' }] : [
  ...(canFollowLatest.value ? [{ label: t('console.key.v8cc4d4922b'), value: 'latest' }] : []),
  { label: t('console.key.vccb2968fa4'), value: 'custom' },
  ...(configuration.value?.versionMode === 'fixed' && configuration.value.codexVersion && (configuration.value.client === 'cli' || configuration.value.desktopVersion && configuration.value.desktopBuild) ? [{ label: t('console.key.profile.fixedPreset'), value: 'fixed' }] : []),
])
// 输入一变化就取消旧预览，防抖期间和未完成的草稿都不能显示上一次请求的结果。
watch([provider, configuration, inherited, loading], ([kind, current, inherit, pending], _, onCleanup) => {
  preview.value = ''; previewError.value = ''; previewBusy.value = false
  if (!current || pending) return
  const value = inherit ? null : effectiveProfile(kind, current)
  if (value) previewError.value = previewIssue(kind, value)
  if (previewError.value) return
  const controller = new AbortController()
  previewBusy.value = true
  const timer = setTimeout(() => void showPreview(kind, value, controller.signal), 300)
  onCleanup(() => { clearTimeout(timer); controller.abort() })
}, { immediate: true })
</script>
<template>
<div v-if="scope === 'global'" class="up-global" :inert="disabled || loading || !configuration">
    <USegmented v-if="!fixedProvider" v-model="provider" :disabled="disabled" :options="[{ value: 'openai', label: 'OpenAI' }, { value: 'anthropic', label: 'Anthropic' }]" :aria-label="t('console.key.profile.provider')" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <template v-if="provider === 'openai'">
          <SettingRow id="io-preset" :label="t('console.key.profile.preset')" :description="followsRequest ? t('console.key.profile.codexFollowHint') : policy === 'custom' ? t('console.key.v593ae744bc') : undefined"><USelect v-model="preset" :options="presetOptions" :aria-label="t('console.key.profile.preset')" /></SettingRow>
          <SettingRow id="io-entry" :label="t('console.key.profile.cliEntry')" :description="isCli ? undefined : t('console.key.v475f25040f')" :dimmed="!isCli"><USelect v-model="entry" :disabled="!isCli" :options="[{ label: t('console.key.v1a2c380dae'), value: 'core' }, { label: t('console.key.v12f9901bd5'), value: 'tui' }, { label: t('console.key.v1ee62f785d'), value: 'exec' }]" :aria-label="t('console.key.profile.cliEntry')" /></SettingRow>
          <SettingRow id="io-policy" :label="t('console.key.profile.versionMode')" :dimmed="followsRequest"><USelect v-model="policy" :disabled="followsRequest" :options="openaiPolicyOptions" :aria-label="t('console.key.profile.versionMode')" /></SettingRow>
          <SettingRow id="io-lag" :label="t('console.key.profile.versionLag')" :description="policy === 'latest' ? t('console.key.v971bb7d0f6') : t('console.key.v31439f0dfd')" :dimmed="policy !== 'latest'"><UInput v-model="lag" align="end" placeholder="0" :disabled="policy !== 'latest'" :aria-label="t('console.key.profile.versionLag')" mono /></SettingRow>
          <SettingRow id="io-term" :label="t('console.key.profile.terminal')" :description="t('console.key.v79d859c719')"><UInput v-model="terminal" :disabled="!presetBased" class="is-wide" :aria-label="t('console.key.profile.terminal')" mono /></SettingRow>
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
          <div class="up__preview"><span class="faint">{{ t('console.key.v13d61fea9f') }}</span><code class="mono">{{ previewBusy ? t('console.loading') : previewText }}</code></div>
        </template>
  </div>

  <div v-else class="idf" :inert="disabled || loading || !configuration">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <USegmented v-model="provider" size="sm" :aria-label="t('console.key.vdac428ab1a')" :options="[{ label: 'OpenAI', value: 'openai' }, { label: 'Anthropic', value: 'anthropic' }]">
      <template #icon="{ option }"><ProviderMark :provider="option.value" :label="false" :size="16" /></template>
    </USegmented>

    <UFormGrid v-if="provider === 'openai'">
      <UField :label="t('console.key.profile.preset')" :hint="followsRequest ? t('console.key.profile.codexFollowHint') : undefined"><USelect v-model="preset" :options="presetOptions" :aria-label="t('console.key.v86e55a55e1')" /></UField>
      <UField :label="t('console.key.profile.cliEntry')" :hint="t('console.key.v475f25040f')"><USelect v-model="entry" :disabled="!isCli" :options="[{ label: t('console.key.v1a2c380dae'), value: 'core' }, { label: t('console.key.v12f9901bd5'), value: 'tui' }, { label: t('console.key.v1ee62f785d'), value: 'exec' }]" :aria-label="t('console.key.profile.cliEntry')" /></UField>
      <UField :label="t('console.key.profile.versionMode')"><USelect v-model="policy" :disabled="followsRequest" :options="openaiPolicyOptions" :aria-label="t('console.key.vdb0b9c8206')" /></UField>
      <UField :label="t('console.key.profile.versionLag')" :hint="t('console.key.v7da0ed2f9c')"><UInput v-model="lag" placeholder="0" :disabled="policy !== 'latest'" :aria-label="t('console.key.profile.versionLag')" mono /></UField>
      <UField :label="t('console.key.profile.terminal')"><UInput v-model="terminal" :disabled="!presetBased" :placeholder="t('console.key.v79d859c719')" :aria-label="t('console.key.profile.terminal')" mono /></UField>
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
      <code class="mono">{{ previewBusy ? t('console.loading') : previewText || '—' }}</code>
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
