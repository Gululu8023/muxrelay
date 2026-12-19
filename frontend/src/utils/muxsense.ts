export type MuxSenseConfigIssue = 'baseUrl'
/** 创建视频时供网关选路与校验权限，不改变客户端的对话模型。 */
export const MUXSENSE_DEFAULT_MODEL = 'gpt-6.3-astra'

/** 与 MuxSense 的启动配置合同一致，校验不读取或处理密钥。 */
export function muxSenseConfigIssue(baseUrl: string): MuxSenseConfigIssue | null {
  let gateway: URL
  try { gateway = new URL(baseUrl) } catch { return 'baseUrl' }
  if (gateway.username || gateway.password || gateway.search || gateway.hash
    || !['https:', 'http:'].includes(gateway.protocol)) return 'baseUrl'
  return null
}

export interface MuxSenseConfigInput {
  apiKey: string
  baseUrl: string
  /** 写在 mcp_servers.muxsense 上方的单行注释。 */
  note?: string
  /** 写在 GATEWAY_MODEL 上方的单行注释。 */
  modelNote?: string
}

const tomlComment = (text?: string) => text ? `# ${text.replace(/\s+/g, ' ')}\n` : ''

/** 生成 Codex 的 TOML 配置，与模型提供商一样直写密钥；音频与视频由 MuxSense 默认启用，不生成独立能力开关。 */
export function buildMuxSenseConfig(input: MuxSenseConfigInput): string {
  if (muxSenseConfigIssue(input.baseUrl)) throw new Error('Invalid MuxSense baseUrl')
  if (!input.apiKey) throw new Error('Missing gateway key')
  // Codex 在 Windows 上也能直接解析 npx，不需要 cmd 包装。
  return `${tomlComment(input.note)}[mcp_servers.muxsense]
command = "npx"
args = ["-y","muxsense-mcp@latest"]
startup_timeout_sec = 30
tool_timeout_sec = 300

[mcp_servers.muxsense.env]
GATEWAY_BASE_URL = ${JSON.stringify(input.baseUrl.replace(/\/+$/, ''))}
GATEWAY_API_KEY = ${JSON.stringify(input.apiKey)}
${tomlComment(input.modelNote)}GATEWAY_MODEL = ${JSON.stringify(MUXSENSE_DEFAULT_MODEL)}`
}
