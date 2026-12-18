import { buildClaudeConfig, buildCodexConfig } from '@/utils/client'
import { buildMuxSenseConfig, muxSenseConfigIssue } from '@/utils/muxsense'
import type { MuxSenseFormat, MuxSenseKeyMode } from '@/utils/muxsense'

export type KeyUseClient = 'codex' | 'claude' | 'muxsense'
export interface KeyUseConfigInput {
  client: KeyUseClient
  baseUrl: string
  claudeBaseUrl: string
  websocketEnabled: boolean
  requiresOpenaiAuth: boolean
  withMuxSense: boolean
  muxSenseFormat: MuxSenseFormat
  muxSenseKeyMode: MuxSenseKeyMode
  windows: boolean
  muxSenseModel: string
  muxSenseNote?: string
  muxSenseEnvNote?: string
}

export function hasMuxSense(input: KeyUseConfigInput): boolean {
  return input.client === 'muxsense' || input.client === 'codex' && input.withMuxSense
}

export function keyUseConfigIssue(input: KeyUseConfigInput) {
  return hasMuxSense(input) ? muxSenseConfigIssue(input.baseUrl, input.muxSenseModel) : null
}

/** 按整次复制判断密钥需求，Codex 登录设置只影响 Provider 本身。 */
export function keyUseConfigNeedsSecret(input: KeyUseConfigInput): boolean {
  return input.client === 'claude' || input.client === 'codex' && !input.requiresOpenaiAuth
    || hasMuxSense(input) && input.muxSenseKeyMode === 'inline'
}

export function buildKeyUseConfig(input: KeyUseConfigInput, apiKey: string): string {
  if (input.client === 'claude') return buildClaudeConfig({ apiKey, baseUrl: input.claudeBaseUrl })
  const mcp = () => buildMuxSenseConfig({
    apiKey, baseUrl: input.baseUrl, windows: input.windows, model: input.muxSenseModel,
    format: input.client === 'codex' ? 'codex' : input.muxSenseFormat, keyMode: input.muxSenseKeyMode,
    note: input.muxSenseNote, envNote: input.muxSenseEnvNote,
  })
  if (input.client === 'muxsense') return mcp()
  const provider = buildCodexConfig({ apiKey, baseUrl: input.baseUrl, websocketEnabled: input.websocketEnabled, requiresOpenaiAuth: input.requiresOpenaiAuth })
  return input.withMuxSense ? `${provider}\n\n${mcp()}` : provider
}
