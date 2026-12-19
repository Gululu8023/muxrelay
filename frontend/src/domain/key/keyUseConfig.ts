import { buildClaudeConfig, buildCodexConfig } from '@/utils/client'
import { buildMuxSenseConfig, muxSenseConfigIssue } from '@/utils/muxsense'

export type KeyUseClient = 'codex' | 'claude'
export interface KeyUseConfigInput {
  client: KeyUseClient
  baseUrl: string
  claudeBaseUrl: string
  websocketEnabled: boolean
  withMuxSense: boolean
  muxSenseNote?: string
  muxSenseModelNote?: string
}

/** 音视频理解通过配套的 MuxSense MCP 提供，目前只为 Codex 生成。 */
export function hasMuxSense(input: KeyUseConfigInput): boolean {
  return input.client === 'codex' && input.withMuxSense
}

export function keyUseConfigIssue(input: KeyUseConfigInput) {
  return hasMuxSense(input) ? muxSenseConfigIssue(input.baseUrl) : null
}

/** 两种客户端的配置都直写密钥，调用方只在明确复制或导入时传入明文。 */
export function buildKeyUseConfig(input: KeyUseConfigInput, apiKey: string): string {
  if (input.client === 'claude') return buildClaudeConfig({ apiKey, baseUrl: input.claudeBaseUrl })
  const provider = buildCodexConfig({ apiKey, baseUrl: input.baseUrl, websocketEnabled: input.websocketEnabled })
  if (!hasMuxSense(input)) return provider
  return `${provider}\n\n${buildMuxSenseConfig({ apiKey, baseUrl: input.baseUrl, note: input.muxSenseNote, modelNote: input.muxSenseModelNote })}`
}
