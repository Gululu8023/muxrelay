// Synthetic-only checks, run with: node --test frontend/tests/keyUseConfig.test.mjs
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import ts from 'typescript'

const dataModule = code => `data:text/javascript;base64,${Buffer.from(code).toString('base64')}`
const mocks = {
  '@/api/constants': dataModule('export const API_BASE_URL = ""'),
  '@/brand/brand': dataModule('export const BRAND = { name: "MuxRelay" }'),
  '@/i18n': dataModule('export const t = key => key'),
}
async function sourceModule(path, imports = mocks) {
  const source = await readFile(new URL(`../src/${path}`, import.meta.url), 'utf8')
  return sourceUrl(source, imports)
}
function sourceUrl(source, imports) {
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } })
  return dataModule(outputText.replace(/from (['"])([^'"]+)\1/g, (statement, quote, name) => {
    assert.ok(imports[name], `Unexpected runtime dependency: ${name}`)
    return `from ${quote}${imports[name]}${quote}`
  }).replaceAll('import.meta.env', '({ DEV: false })'))
}
const muxsenseUrl = await sourceModule('utils/muxsense.ts')
const clientUrl = await sourceModule('utils/client.ts')
const keyUseUrl = await sourceModule('domain/key/keyUseConfig.ts', {
  '@/utils/client': clientUrl, '@/utils/muxsense': muxsenseUrl,
})
const { buildKeyUseConfig, keyUseConfigIssue } = await import(keyUseUrl)
const { muxSenseConfigIssue } = await import(muxsenseUrl)
const clients = await import(clientUrl)
const { copyKeyText } = await import(await sourceModule('domain/key/copyKeyText.ts'))
const syntheticKey = 'synthetic-ONLY-"\\{key}'
const base = {
  client: 'codex', baseUrl: 'https://gateway.example.test/prefix/v1', claudeBaseUrl: 'https://gateway.example.test/claude',
  websocketEnabled: false, withMuxSense: false, muxSenseNote: 'synthetic note', muxSenseModelNote: 'synthetic model note',
}

test('all client, websocket and MCP combinations write the key and keep provider behavior', () => {
  let checked = 0
  for (const client of ['codex', 'claude'])
    for (const websocketEnabled of [false, true])
      for (const withMuxSense of [false, true]) {
        const input = { ...base, client, websocketEnabled, withMuxSense }
        const config = buildKeyUseConfig(input, syntheticKey)
        const hasMcp = client === 'codex' && withMuxSense
        assert.ok(config.includes(JSON.stringify(syntheticKey)))
        assert.ok(!config.includes('••••'))
        assert.ok(!buildKeyUseConfig(input, '••••••••').includes(JSON.stringify(syntheticKey)))
        if (client === 'codex') {
          const provider = clients.buildCodexConfig({ apiKey: syntheticKey, baseUrl: base.baseUrl, websocketEnabled })
          assert.ok(config.startsWith(provider))
          assert.equal(config.includes('supports_websockets = true'), websocketEnabled)
          assert.ok(provider.includes(`# console.key.codexAuthComment\nrequires_openai_auth = false\nexperimental_bearer_token = ${JSON.stringify(syntheticKey)}\n`))
          assert.ok(provider.endsWith('[model_providers.custom.http_headers]\nX-OpenAI-Actor-Authorization = "proxy-managed"'))
        } else {
          assert.deepEqual(JSON.parse(config), JSON.parse(clients.buildClaudeConfig({ apiKey: syntheticKey, baseUrl: base.claudeBaseUrl })))
        }
        assert.equal(config.includes('[mcp_servers.muxsense]'), hasMcp)
        if (hasMcp) {
          assert.ok(config.includes('\n\n# synthetic note\n[mcp_servers.muxsense]\ncommand = "npx"\nargs = ["-y","muxsense-mcp@latest"]\n'))
          const mcp = config.slice(config.indexOf('[mcp_servers.muxsense]'))
          const [server, env] = mcp.split('\n[mcp_servers.muxsense.env]\n')
          assert.ok(server.endsWith('startup_timeout_sec = 30\ntool_timeout_sec = 300\n'))
          assert.equal(env, `GATEWAY_BASE_URL = ${JSON.stringify(base.baseUrl)}\nGATEWAY_API_KEY = ${JSON.stringify(syntheticKey)}\n# synthetic model note\nGATEWAY_MODEL = "gpt-6.3-astra"`)
          assert.ok(!config.includes('env_vars'))
        }
        checked++
      }
  assert.equal(checked, 8)
})

test('CC Switch only receives the provider config', () => {
  for (const websocketEnabled of [false, true]) {
    const input = { apiKey: syntheticKey, baseUrl: base.baseUrl, websocketEnabled, providerName: 'Synthetic provider' }
    const url = new URL(clients.buildCodexCcSwitchImportDeeplink(input))
    const provider = Buffer.from(url.searchParams.get('config'), 'base64').toString('utf8')
    assert.equal(provider, clients.buildCodexConfig(input))
    assert.ok(!provider.includes('muxsense'))
    assert.equal(url.searchParams.get('apiKey'), syntheticKey)
  }
  const input = { apiKey: syntheticKey, baseUrl: `${base.claudeBaseUrl}/`, usageBaseUrl: base.baseUrl, providerName: 'Synthetic Claude' }
  const url = new URL(clients.buildClaudeCcSwitchImportDeeplink(input))
  const provider = Buffer.from(url.searchParams.get('config'), 'base64').toString('utf8')
  assert.equal(provider, clients.buildClaudeConfig(input))
  assert.deepEqual(JSON.parse(provider).env, {
    ANTHROPIC_BASE_URL: base.claudeBaseUrl,
    ANTHROPIC_AUTH_TOKEN: syntheticKey,
    CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY: '1',
    CLAUDE_CODE_GATEWAY_HINT_HEADERS: '1',
  })
  assert.equal(url.searchParams.get('app'), 'claude')
  assert.equal(url.searchParams.get('endpoint'), base.claudeBaseUrl)
  assert.equal(url.searchParams.get('apiKey'), syntheticKey)
  assert.equal(url.searchParams.get('configFormat'), 'json')
  assert.equal(url.searchParams.get('usageAutoInterval'), '30')
  const usage = Function(`return ${Buffer.from(url.searchParams.get('usageScript'), 'base64').toString('utf8')}`)()
  assert.equal(usage.request.url, `${base.baseUrl}/usage`)
  assert.equal(usage.request.headers.Authorization, `Bearer ${syntheticKey}`)
})

test('MCP URL validation matches startup requirements', () => {
  assert.throws(() => buildKeyUseConfig({ ...base, withMuxSense: true }, ''), /Missing gateway key/)
  for (const baseUrl of ['https://gateway.example.test/v1', 'https://192.0.2.10/v1', 'http://localhost:8080/v1', 'http://127.0.0.1:8080/v1', 'http://[::1]:8080/v1', 'http://gateway.example.test/v1', 'http://192.0.2.10/v1', 'http://10.0.0.8/v1', 'http://localhost.example.test/v1', 'http://localhost./v1']) {
    assert.equal(muxSenseConfigIssue(baseUrl), null)
  }
  for (const baseUrl of ['ftp://localhost/v1', 'not a URL', 'https://user:password@example.test/v1', 'https://example.test/v1?x=1', 'https://example.test/v1#fragment']) {
    assert.equal(muxSenseConfigIssue(baseUrl), 'baseUrl')
    assert.throws(() => buildKeyUseConfig({ ...base, withMuxSense: true, baseUrl }, syntheticKey), /Invalid MuxSense baseUrl/)
    for (const client of ['codex', 'claude']) {
      const providerOnly = { ...base, client, baseUrl }
      assert.equal(keyUseConfigIssue(providerOnly), null)
      assert.doesNotThrow(() => buildKeyUseConfig(providerOnly, syntheticKey))
    }
  }
})

let dialogCase = 0
async function loadDialogActions(rootUrl, admin = false) {
  const id = dialogCase++
  const stateUrl = dataModule(`export const state = { reveals: 0, usageReads: 0, settingsReads: 0, copies: [], id: ${id} }`)
  const keyApiUrl = dataModule(`import { state } from '${stateUrl}';
    export async function revealApiKey(id) { state.reveals++; state.revealedId = id; return { plaintextKey: ${JSON.stringify(syntheticKey)} } }
    export async function getKeyUsageConfig() { state.usageReads++; return { plaintextKey: ${JSON.stringify(syntheticKey)}, claudePublicUrl: 'https://example.test/claude' } }`)
  const clipboardUrl = dataModule(`import { state } from '${stateUrl}'; export async function copyKeyText(text) { state.copies.push(text); return true }`)
  const dialogSource = await readFile(new URL('../src/domain/key/KeyUseDialog.vue', import.meta.url), 'utf8')
  const script = dialogSource.match(/<script setup lang="ts">([\s\S]*?)<\/script>/)[1]
  const props = `function defineProps() { return ${admin ? '{ keyItem: { id: "synthetic-key-id", name: "Synthetic admin" } }' : '{ self: { name: "Synthetic", providerKinds: ["openai"] } }'} }; function defineEmits() { return () => {} };`
  const vueMock = dataModule('export const ref = value => ({ value }); export const computed = read => ({ get value() { return typeof read === "function" ? read() : read.get() }, set value(value) { read.set(value) } }); export const watch = () => {}; export const onScopeDispose = () => {}')
  const providerMock = dataModule(`export { buildCodexCcSwitchImportDeeplink, buildClaudeCcSwitchImportDeeplink } from '${clientUrl}'; export const resolveServiceRootUrl = () => ${JSON.stringify(rootUrl)}`)
  const component = await import(sourceUrl(`${props}\n${script}\nexport { client, codexWebsocket, codexMuxSense, configInput, includesMuxSense, withMuxSense, configIssue, preview, useSecret, error };`, {
    vue: vueMock, '@/api/modules/keys': keyApiUrl, '@/api/modules/key-usage': keyApiUrl,
    './copyKeyText': clipboardUrl, './keyUseConfig': keyUseUrl,
    '@/api/request': dataModule(`import { state } from '${stateUrl}'; export default async request => { state.settingsReads++; state.settingsUrl = request.url; return { publicUrl: "https://example.test/claude" } }`),
    '@/composables/useToast': dataModule('export const useToast = () => ({ push() {} })'),
    '@/utils/errors': dataModule('export const operationError = cause => cause.message'),
    '@/utils/client': providerMock, '@/i18n': mocks['@/i18n'],
  }))
  return { component, state: (await import(stateUrl)).state, dialogSource }
}

test('Codex switches show off for Claude and restore their choices when switching back', async () => {
  const { component: ui, dialogSource } = await loadDialogActions('https://gateway.example.test')
  for (const binding of ['codexWebsocket', 'codexMuxSense']) {
    assert.ok(dialogSource.includes(`<USwitch v-model="${binding}"`))
    assert.equal(ui[binding].value, false)
    ui[binding].value = true
    assert.equal(ui[binding].value, true)
  }
  assert.equal((dialogSource.match(/:disabled="client !== 'codex' \|\| busy"/g) ?? []).length, 2)
  assert.equal(ui.includesMuxSense.value, true)
  assert.ok(ui.preview.value.includes('supports_websockets = true'))
  assert.ok(ui.preview.value.includes('[mcp_servers.muxsense]'))
  ui.client.value = 'claude'
  assert.equal(ui.codexWebsocket.value, false)
  assert.equal(ui.codexMuxSense.value, false)
  assert.equal(ui.configInput.value.websocketEnabled, false)
  assert.equal(ui.includesMuxSense.value, false)
  assert.ok(!ui.preview.value.includes('supports_websockets'))
  assert.ok(!ui.preview.value.includes('muxsense'))
  assert.equal(JSON.parse(ui.preview.value).env.ANTHROPIC_AUTH_TOKEN, '••••••••')
  ui.client.value = 'codex'
  assert.equal(ui.codexWebsocket.value, true)
  assert.equal(ui.codexMuxSense.value, true)
  ui.codexWebsocket.value = false
  ui.codexMuxSense.value = false
  assert.ok(!ui.preview.value.includes('supports_websockets'))
  assert.equal(ui.includesMuxSense.value, false)
})

test('actual dialog copy actions reject invalid MCP config before reading keys or writing clipboard', async () => {
  const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window')
  try {
    globalThis.window = { location: { href: '' } }
    {
      const { component: ui, state } = await loadDialogActions('ftp://gateway.example.test')
      ui.client.value = 'codex'
      ui.withMuxSense.value = true
      assert.equal(ui.configIssue.value, 'baseUrl')
      assert.equal(ui.preview.value, '')
      await ui.useSecret('config')
      assert.equal(state.reveals, 0)
      assert.equal(state.usageReads, 0)
      assert.equal(state.copies.length, 0)
      assert.equal(ui.error.value, 'console.key.mcpInvalidBaseUrl')
      await ui.useSecret('import')
      assert.equal(state.usageReads, 1)
      const imported = new URL(window.location.href)
      assert.ok(!Buffer.from(imported.searchParams.get('config'), 'base64').toString('utf8').includes('muxsense'))
    }
    for (const rootUrl of ['http://gateway.example.test', 'http://192.0.2.10', 'http://localhost:8080', 'http://127.0.0.1:8080', 'http://[::1]:8080']) {
      const { component: ui, state } = await loadDialogActions(rootUrl)
      ui.client.value = 'codex'
      ui.withMuxSense.value = true
      await ui.useSecret('config')
      assert.equal(state.usageReads, 1)
      assert.equal(state.copies.length, 1)
      assert.ok(state.copies[0].includes('GATEWAY_MODEL = "gpt-6.3-astra"'))
      assert.ok(!ui.preview.value.includes(JSON.stringify(syntheticKey)))
    }
  } finally {
    if (originalWindow) Object.defineProperty(globalThis, 'window', originalWindow)
    else delete globalThis.window
  }
})

test('admin and key usage actions read their own key and keep Claude routing and previews correct', async () => {
  const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window')
  try {
    globalThis.window = { location: { href: '' } }
    for (const admin of [false, true]) {
      for (const client of ['codex', 'claude']) {
        const { component: ui, state } = await loadDialogActions('https://gateway.example.test', admin)
        ui.client.value = client
        ui.withMuxSense.value = true
        assert.equal(state.reveals + state.usageReads, 0)
        assert.ok(!ui.preview.value.includes(JSON.stringify(syntheticKey)))
        await ui.useSecret('config')
        assert.equal(state.reveals, Number(admin))
        assert.equal(state.usageReads, Number(!admin))
        if (admin) assert.equal(state.revealedId, 'synthetic-key-id')
        assert.equal(state.settingsReads, Number(admin && client === 'claude'))
        if (state.settingsReads) assert.equal(state.settingsUrl, '/api/admin/claude/settings')
        assert.ok(state.copies[0].includes(JSON.stringify(syntheticKey)))
        assert.ok(!ui.preview.value.includes(JSON.stringify(syntheticKey)))
        if (client === 'claude') {
          assert.equal(JSON.parse(state.copies[0]).env.ANTHROPIC_BASE_URL, 'https://example.test/claude')
          assert.ok(!state.copies[0].includes('muxsense'))
        } else {
          assert.ok(state.copies[0].includes('[mcp_servers.muxsense.env]'))
        }
        await ui.useSecret('import')
        assert.equal(state.reveals, 2 * Number(admin))
        assert.equal(state.usageReads, 2 * Number(!admin))
        const imported = new URL(window.location.href)
        const config = Buffer.from(imported.searchParams.get('config'), 'base64').toString('utf8')
        assert.equal(imported.searchParams.get('app'), client)
        assert.equal(imported.searchParams.get('apiKey'), syntheticKey)
        assert.ok(!config.includes('muxsense'))
        assert.ok(!ui.preview.value.includes(JSON.stringify(syntheticKey)))
        if (client === 'claude') assert.equal(JSON.parse(config).env.ANTHROPIC_BASE_URL, 'https://example.test/claude')
      }
    }
  } finally {
    if (originalWindow) Object.defineProperty(globalThis, 'window', originalWindow)
    else delete globalThis.window
  }
})

test('clipboard rejection does not invoke fallback and fallback never puts secrets in the DOM', async () => {
  const originalNavigator = Object.getOwnPropertyDescriptor(globalThis, 'navigator')
  const originalDocument = Object.getOwnPropertyDescriptor(globalThis, 'document')
  let fallbackCalls = 0
  const setNavigator = value => Object.defineProperty(globalThis, 'navigator', { configurable: true, value })
  try {
    globalThis.document = { execCommand() { fallbackCalls++; throw new Error('Unexpected fallback') } }
    let written
    setNavigator({ clipboard: { async writeText(text) { written = text } } })
    assert.equal(await copyKeyText(syntheticKey), true)
    assert.equal(written, syntheticKey)
    setNavigator({ clipboard: { async writeText() { throw new Error('Denied') } } })
    assert.equal(await copyKeyText(syntheticKey), false)
    assert.equal(fallbackCalls, 0)
    setNavigator({})
    let listener
    let removed = 0
    globalThis.document = {
      addEventListener(type, callback, options) { assert.equal(type, 'copy'); assert.deepEqual(options, { capture: true, once: true }); listener = callback },
      removeEventListener(type, callback, capture) { assert.equal(type, 'copy'); assert.equal(callback, listener); assert.equal(capture, true); removed++ },
      execCommand(command) {
        assert.equal(command, 'copy')
        listener({ preventDefault() {}, stopImmediatePropagation() {}, clipboardData: { setData(type, text) { assert.equal(type, 'text/plain'); written = text } } })
        return true
      },
    }
    written = undefined
    assert.equal(await copyKeyText(syntheticKey), true)
    assert.equal(written, syntheticKey)
    assert.equal(removed, 1)
    document.execCommand = () => { listener({ preventDefault() {}, stopImmediatePropagation() {}, clipboardData: null }); return true }
    assert.equal(await copyKeyText(syntheticKey), false)
    assert.equal(removed, 2)
    document.execCommand = () => { throw new Error('Denied') }
    assert.equal(await copyKeyText(syntheticKey), false)
    assert.equal(removed, 3)
  } finally {
    if (originalNavigator) Object.defineProperty(globalThis, 'navigator', originalNavigator)
    else delete globalThis.navigator
    if (originalDocument) Object.defineProperty(globalThis, 'document', originalDocument)
    else delete globalThis.document
  }
})

test('localized messages are literal and both languages have matching keys', async () => {
  const zh = JSON.parse(await readFile(new URL('../src/i18n/zh-CN/console.json', import.meta.url), 'utf8')).console.key
  const en = JSON.parse(await readFile(new URL('../src/i18n/en/console.json', import.meta.url), 'utf8')).console.key
  assert.deepEqual(Object.keys(zh).sort(), Object.keys(en).sort())
  for (const messages of [zh, en]) {
    for (const token of ['env_key', 'requires_openai_auth', 'experimental_bearer_token', 'http_headers', 'X-OpenAI-Actor-Authorization', 'API Key']) assert.ok(messages.codexAuthComment.includes(token))
    assert.ok(messages.mcpModelComment.includes('gpt-6.3-astra'))
    // 这几条会写成单行 TOML 注释，不能含换行。
    for (const key of ['codexAuthComment', 'muxSenseHint', 'mcpModelComment']) assert.ok(!/[\r\n]/.test(messages[key]))
  }
})
