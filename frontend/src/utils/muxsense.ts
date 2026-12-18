export type MuxSenseFormat = 'codex' | 'json'
export type MuxSenseKeyMode = 'inline' | 'environment'
export type MuxSenseConfigIssue = 'baseUrl' | 'model'
export const MUXSENSE_DEFAULT_MODEL = 'gpt-6.3-astra'

/** 与 MuxSense 的启动配置合同一致，校验不读取或处理密钥。 */
export function muxSenseConfigIssue(baseUrl: string, model: string): MuxSenseConfigIssue | null {
  let gateway: URL
  try { gateway = new URL(baseUrl) } catch { return 'baseUrl' }
  const loopback = ['localhost', '127.0.0.1', '[::1]', '::1'].includes(gateway.hostname.toLowerCase())
  if (gateway.username || gateway.password || gateway.search || gateway.hash
    || gateway.protocol !== 'https:' && !(gateway.protocol === 'http:' && loopback)) return 'baseUrl'
  if (!/^[A-Za-z0-9._:/-]{1,200}$/.test(model.trim() || MUXSENSE_DEFAULT_MODEL)) return 'model'
  return null
}

export interface MuxSenseConfigInput {
  apiKey: string
  baseUrl: string
  format: MuxSenseFormat
  keyMode: MuxSenseKeyMode
  windows: boolean
  model: string
  /** 说明文字仅 TOML 写为单行注释；JSON 不支持注释，忽略。 */
  note?: string
  /** 环境变量模式下写在 env_vars 上方的注释。 */
  envNote?: string
}

const tomlComment = (text?: string) => text ? `# ${text.replace(/\s+/g, ' ')}\n` : ''

/** 音频与视频由 MuxSense 默认启用，不生成独立能力开关。 */
export function buildMuxSenseConfig(input: MuxSenseConfigInput): string {
  const issue = muxSenseConfigIssue(input.baseUrl, input.model)
  if (issue) throw new Error(`Invalid MuxSense ${issue}`)
  if (input.keyMode === 'inline' && !input.apiKey) throw new Error('Missing gateway key')
  const command = input.windows ? 'cmd' : 'npx'
  const args = [...(input.windows ? ['/d', '/c', 'npx'] : []), '-y', 'muxsense-mcp@0.1.0-beta.1']
  const env: Record<string, string> = { GATEWAY_BASE_URL: input.baseUrl.replace(/\/+$/, '') }
  if (input.keyMode === 'inline') env.GATEWAY_API_KEY = input.apiKey
  else if (input.format === 'json') env.GATEWAY_API_KEY = '${GATEWAY_API_KEY}'
  env.GATEWAY_MODEL = input.model.trim() || MUXSENSE_DEFAULT_MODEL

  if (input.format === 'json') return JSON.stringify({ mcpServers: { muxsense: { command, args, env } } }, null, 2)
  return `${tomlComment(input.note)}[mcp_servers.muxsense]
command = ${JSON.stringify(command)}
args = ${JSON.stringify(args)}
startup_timeout_sec = 30
tool_timeout_sec = 300${input.keyMode === 'environment' ? `\n${tomlComment(input.envNote)}env_vars = ["GATEWAY_API_KEY"]` : ''}

[mcp_servers.muxsense.env]
${Object.entries(env).map(([key, value]) => `${key} = ${JSON.stringify(value)}`).join('\n')}`
}
