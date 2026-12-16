import type { ProviderRequestProfile, ProviderRequestProfiles } from '@/api/modules/settings/profiles'
import { sameConfig } from '@/patterns/mergeConfig'

// 每个平台的身份是一次完整选择。即便模式相同，也不能把不同版本的终端、系统或架构拼在一起。
export const identityProviders = ['openai', 'anthropic'] as const

// 已识别的前缀即使版本尚未输入也不能使用旧配套头；未知前缀则沿用已有的配套头。
export function codexAgentVersion(userAgent: unknown) {
  return /^(?:Codex Desktop|codex-tui|codex_exec|codex_cli_rs)\/([^ ]*)/.exec(String(userAgent))?.[1]
}

// 预览、核对和提交共用同一份有效配置。只在副本里去掉可推导的配套头，撤销输入时原 UA 仍能用原来的头。
export function effectiveProfile(provider: string, input: ProviderRequestProfile) {
  const profile = { ...input }
  if (provider === 'openai' && profile.mode === 'custom' && codexAgentVersion(profile.userAgent) !== undefined) {
    delete profile.originator; delete profile.codexVersion
  }
  // 仅这两个平台的可选字段把 null 和缺省视为同义。整份覆盖的删除和其他配置映射仍区分二者。
  const optional = provider === 'openai'
    ? ['versionLag', 'cliEntry', 'originator', 'osType', 'osVersion', 'arch', 'terminal', 'codexVersion', 'desktopVersion', 'desktopBuild']
    : provider === 'anthropic' ? ['version', 'userAgent'] : []
  for (const field of optional) if (profile[field] === null) delete profile[field]
  return profile
}

export function effectiveProfiles(source: ProviderRequestProfiles, saved?: ProviderRequestProfiles): ProviderRequestProfiles {
  const result = { ...source }
  for (const provider of identityProviders) {
    const value = source[provider], original = saved?.[provider]
    if (!value || value.inherit) continue
    const profile = effectiveProfile(provider, value)
    // 保存其他设置时原样回传未修改的身份，避免触发后端对旧配置的重新校验。
    result[provider] = original && sameConfig(profile, effectiveProfile(provider, original)) ? original : profile
  }
  return result
}

// 冲突核对只比较实际发送的字段。若保留了本地自定义 UA，回填草稿还要保留撤销输入所需的配套头。
// 只操作合并产生的独立副本，Key 的安装种子仍由外层单独合并。
export function retainCustomDraft(merged: ProviderRequestProfile | null | undefined, local: ProviderRequestProfile | undefined) {
  if (merged?.mode !== 'custom' || local?.mode !== 'custom') return
  const { installationSeed: _seed, ...profile } = local
  if (sameConfig(merged, effectiveProfile('openai', profile))) Object.assign(merged, profile)
}

export function profileConflict(baseline: unknown, draft: unknown, latest: unknown) {
  return !sameConfig(baseline, draft) && !sameConfig(baseline, latest) && !sameConfig(draft, latest)
}
