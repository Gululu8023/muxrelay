import { API_BASE_URL } from '@/api/constants'
import { BRAND } from '@/brand/brand'
import { t } from '@/i18n'

// CC Switch 使用固定的 custom 表名；显示名独立读取品牌配置。
const CODEX_PROVIDER_ID = 'custom'
export const CODEX_WEBSOCKET_ENABLED_BY_DEFAULT = false

interface CodexConfigInput {
  apiKey: string
  baseUrl: string
  websocketEnabled?: boolean
}

/**
 * 模板固定跳过 Codex 登录、直写密钥，并声明由网关代管 Actor 身份（原生生图需要）。
 * 合并时移除旧 env_key；改用登录时删除 token 与代理标记并核对网关凭据，保留其他请求头。
 */
export function buildCodexConfig(input: CodexConfigInput): string {
  const baseUrl = input.baseUrl.replace(/\/+$/, '')
  const websocketEnabled = input.websocketEnabled ?? CODEX_WEBSOCKET_ENABLED_BY_DEFAULT
  // 显式设置 model_catalog_url 会禁用 Codex 内置模型列表的回退机制。
  return `model_provider = "${CODEX_PROVIDER_ID}"
experimental_realtime_ws_base_url = ${JSON.stringify(baseUrl)}

[model_providers.${CODEX_PROVIDER_ID}]
name = ${JSON.stringify(BRAND.name)}
base_url = ${JSON.stringify(baseUrl)}${websocketEnabled ? '\nsupports_websockets = true' : ''}
# ${t('console.key.codexAuthComment')}
requires_openai_auth = false
experimental_bearer_token = ${JSON.stringify(input.apiKey)}

[model_providers.${CODEX_PROVIDER_ID}.capabilities]
remote_compaction = "v2"

[model_providers.${CODEX_PROVIDER_ID}.http_headers]
X-OpenAI-Actor-Authorization = "proxy-managed"`
}

interface ClaudeConfigInput {
  apiKey: string
  baseUrl: string
}

/** 生成 Claude Code 的 `settings.json`；CLI 与 VS Code 扩展共用该文件，模型由客户端经网关模型发现协商。 */
export function buildClaudeConfig(input: ClaudeConfigInput): string {
  return JSON.stringify({
    env: {
      ANTHROPIC_BASE_URL: input.baseUrl.trim().replace(/\/+$/, ''),
      ANTHROPIC_AUTH_TOKEN: input.apiKey,
      CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY: '1',
      CLAUDE_CODE_GATEWAY_HINT_HEADERS: '1',
    },
  }, null, 2)
}

interface CodexCcSwitchImportInput extends CodexConfigInput {
  providerName: string
}

function buildUsageScript(apiKey: string, baseUrl: string) {
  // 导入端的占位符直接替换 JS 源码，不能安全承载含引号的自定义 Key
  // 按本次导入值生成字符串字面量，并转义左花括号，避免值中的占位符被二次替换。
  const url = JSON.stringify(`${baseUrl}/usage`).replaceAll('{', '\\u007b')
  const authorization = JSON.stringify(`Bearer ${apiKey}`).replaceAll('{', '\\u007b')
  // 不限额时省略 total / remaining，避免把无限额度显示成余额为零。
  return `({
  request: {
    url: ${url},
    method: "GET",
    headers: { Authorization: ${authorization} }
  },
  extractor: function(response) {
    return [
      ["daily", ${JSON.stringify(t('console.key.daily'))}],
      ["weekly", ${JSON.stringify(t('console.key.weekly'))}],
      ["thirtyDay", ${JSON.stringify(t('console.key.thirtyDay'))}],
      ["lifetime", ${JSON.stringify(t('console.key.lifetime'))}]
    ].filter(function(entry) { return response[entry[0]] != null; }).map(function(entry) {
      var budget = response[entry[0]];
      var result = {
        planName: entry[1],
        isValid: true,
        used: Number(budget.used),
        unit: response.unit
      };
      if (budget.total === null) {
        result.extra = ${JSON.stringify(t('console.key.unlimited'))};
      } else {
        result.total = Number(budget.total);
        result.remaining = Number(budget.remaining);
      }
      return result;
    });
  }
})`
}

export function buildCodexCcSwitchImportDeeplink(input: CodexCcSwitchImportInput): string {
  const baseUrl = input.baseUrl.replace(/\/+$/, '')
  // 复制与导入共用完整模板；CC Switch 4.0.10+ 按白名单读取，并会将 Provider ID 改为 custom。
  const entries: [string, string][] = [
    ['resource', 'provider'],
    ['app', 'codex'],
    ['name', input.providerName],
    ['homepage', baseUrl],
    ['endpoint', baseUrl],
    ['apiKey', input.apiKey],
    ['config', encodeBase64(buildCodexConfig(input))],
    ['configFormat', 'toml'],
    ['usageEnabled', 'true'],
    [
      'usageScript',
      encodeBase64(buildUsageScript(input.apiKey, baseUrl)),
    ],
    ['usageAutoInterval', '30'],
  ]

  return `ccswitch://v1/import?${new URLSearchParams(entries).toString()}`
}

export function buildClaudeCcSwitchImportDeeplink(input: ClaudeConfigInput & { providerName: string, usageBaseUrl: string }): string {
  // Claude 导入支持嵌入 env，保留网关模型发现设置；不指定模型别名来改写上游模型。
  const entries = new URLSearchParams({
    resource: 'provider', app: 'claude', name: input.providerName,
    endpoint: input.baseUrl.replace(/\/+$/, ''), apiKey: input.apiKey,
    config: encodeBase64(buildClaudeConfig(input)), configFormat: 'json',
    usageEnabled: 'true', usageScript: encodeBase64(buildUsageScript(input.apiKey, input.usageBaseUrl)),
    usageAutoInterval: '30',
  })
  return `ccswitch://v1/import?${entries}`
}

function encodeBase64(value: string) {
  const bytes = new TextEncoder().encode(value)
  let binary = ''
  for (const byte of bytes)
    binary += String.fromCharCode(byte)
  return btoa(binary)
}

export function resolveServiceRootUrl() {
  // Vite 的 /dev 只代理管理接口，客户端协议应直接连接本地后端。
  if (import.meta.env.DEV) return 'http://127.0.0.1:8080'
  const normalizedApiBase = API_BASE_URL.trim().replace(/\/+$/, '')
  if (/^https?:\/\//i.test(normalizedApiBase))
    return normalizedApiBase
  if (typeof window === 'undefined')
    return normalizedApiBase

  const origin = window.location.origin.replace(/\/+$/, '')
  if (!normalizedApiBase)
    return origin
  return `${origin}${normalizedApiBase.startsWith('/')
    ? normalizedApiBase
    : `/${normalizedApiBase}`}`
}
