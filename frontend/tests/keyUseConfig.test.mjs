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
const { buildKeyUseConfig, keyUseConfigIssue, keyUseConfigNeedsSecret } = await import(keyUseUrl)
const { muxSenseConfigIssue } = await import(muxsenseUrl)
const clients = await import(clientUrl)
const { copyKeyText } = await import(await sourceModule('domain/key/copyKeyText.ts'))
const syntheticKey = 'synthetic-ONLY-"\\{key}'
const base = {
  baseUrl: 'https://gateway.example.test/prefix/v1', claudeBaseUrl: 'https://gateway.example.test/claude',
  websocketEnabled: false, requiresOpenaiAuth: true, withMuxSense: false,
  muxSenseFormat: 'codex', muxSenseKeyMode: 'inline', windows: false, muxSenseModel: '',
}

test('all client, OS, auth, websocket and MCP combinations preserve secret and provider behavior', () => {
  let checked = 0
  for (const client of ['codex', 'claude', 'muxsense'])
    for (const windows of [false, true])
      for (const requiresOpenaiAuth of [false, true])
        for (const websocketEnabled of [false, true])
          for (const withMuxSense of [false, true])
            for (const muxSenseFormat of ['codex', 'json'])
              for (const muxSenseKeyMode of ['inline', 'environment']) {
                const input = { ...base, client, windows, requiresOpenaiAuth, websocketEnabled, withMuxSense, muxSenseFormat, muxSenseKeyMode }
                const config = buildKeyUseConfig(input, syntheticKey)
                const hasMcp = client === 'muxsense' || client === 'codex' && withMuxSense
                const needsSecret = client === 'claude' || client === 'codex' && !requiresOpenaiAuth || hasMcp && muxSenseKeyMode === 'inline'
                assert.equal(keyUseConfigNeedsSecret(input), needsSecret)
                assert.equal(config.includes(JSON.stringify(syntheticKey)), needsSecret)
                assert.ok(!config.includes('••••'))
                assert.ok(!buildKeyUseConfig(input, '••••••••').includes(JSON.stringify(syntheticKey)))
                if (!needsSecret) assert.equal(buildKeyUseConfig(input, ''), config)
                if (client === 'codex') {
                  assert.equal(config.startsWith(clients.buildCodexConfig({ ...input, apiKey: syntheticKey })), true)
                  assert.equal(config.includes('supports_websockets = true'), websocketEnabled)
                  assert.equal(config.includes('X-OpenAI-Actor-Authorization'), !requiresOpenaiAuth)
                }
                if (client === 'claude') assert.deepEqual(JSON.parse(config), JSON.parse(clients.buildClaudeConfig({ apiKey: syntheticKey, baseUrl: base.claudeBaseUrl })))
                if (hasMcp) {
                  assert.ok(config.includes('muxsense-mcp@0.1.0-beta.2'))
                  assert.ok(config.includes(base.baseUrl))
                  assert.ok(config.includes('GATEWAY_MODEL'))
                  if (client === 'muxsense' && muxSenseFormat === 'json') {
                    const server = JSON.parse(config).mcpServers.muxsense
                    assert.equal(server.command, windows ? 'cmd' : 'npx')
                    assert.deepEqual(server.args, [...(windows ? ['/d', '/c', 'npx'] : []), '-y', 'muxsense-mcp@0.1.0-beta.2'])
                    assert.equal(server.env.GATEWAY_API_KEY, muxSenseKeyMode === 'inline' ? syntheticKey : '${GATEWAY_API_KEY}')
                    assert.equal(server.env.GATEWAY_MODEL, 'gpt-6.3-astra')
                  } else {
                    assert.ok(config.includes('startup_timeout_sec = 30\ntool_timeout_sec = 300'))
                    assert.equal(config.includes('env_vars = ["GATEWAY_API_KEY"]'), muxSenseKeyMode === 'environment')
                    const envTable = config.split('[mcp_servers.muxsense.env]')[1]
                    assert.equal(envTable.includes('GATEWAY_API_KEY ='), muxSenseKeyMode === 'inline')
                    assert.ok(envTable.includes('GATEWAY_MODEL = "gpt-6.3-astra"'))
                  }
                } else assert.equal(config.includes('mcp_servers'), false)
                checked++
              }
  assert.equal(checked, 192)
})

test('valid model aliases and escaped keys are preserved while CC Switch only receives the provider', () => {
  const config = buildKeyUseConfig({ ...base, client: 'codex', withMuxSense: true, muxSenseModel: '  vendor/model:alias-1.0_test  ' }, syntheticKey)
  assert.ok(config.includes('GATEWAY_MODEL = "vendor/model:alias-1.0_test"'))
  assert.ok(config.includes(`GATEWAY_API_KEY = ${JSON.stringify(syntheticKey)}`))
  for (const requiresOpenaiAuth of [false, true]) {
    const input = { ...base, requiresOpenaiAuth, apiKey: syntheticKey, providerName: 'Synthetic provider' }
    const url = new URL(clients.buildCodexCcSwitchImportDeeplink(input))
    const provider = Buffer.from(url.searchParams.get('config'), 'base64').toString('utf8')
    assert.equal(provider, clients.buildCodexConfig(input))
    assert.ok(!provider.includes('muxsense'))
    assert.equal(url.searchParams.get('apiKey'), syntheticKey)
  }
})

test('MCP model and URL validation matches startup requirements in both credential modes', () => {
  for (const model of ['gpt-6.3-astra', 'vendor/model:alias_1.0-test', 'a'.repeat(200), '', '   ']) {
    assert.equal(muxSenseConfigIssue(base.baseUrl, model), null)
  }
  for (const model of ['a'.repeat(201), 'model name', 'custom-"model', 'model\\name', '模型', 'model\nname', '${MODEL}']) {
    assert.equal(muxSenseConfigIssue(base.baseUrl, model), 'model')
    for (const muxSenseKeyMode of ['inline', 'environment'])
      assert.throws(() => buildKeyUseConfig({ ...base, client: 'muxsense', muxSenseKeyMode, muxSenseModel: model }, syntheticKey), /Invalid MuxSense model/)
  }
  for (const baseUrl of ['https://gateway.example.test/v1', 'https://10.0.0.1/v1', 'http://localhost:8080/v1', 'http://127.0.0.1:8080/v1', 'http://[::1]:8080/v1', 'http://gateway.example.test/v1', 'http://10.0.0.1/v1', 'http://127.0.0.2/v1', 'http://localhost.example.test/v1', 'http://localhost./v1']) {
    assert.equal(muxSenseConfigIssue(baseUrl, ''), null)
  }
  for (const baseUrl of ['ftp://localhost/v1', 'not a URL', 'https://user:password@example.test/v1', 'https://example.test/v1?x=1', 'https://example.test/v1#fragment']) {
    assert.equal(muxSenseConfigIssue(baseUrl, ''), 'baseUrl')
    for (const client of ['codex', 'muxsense']) for (const muxSenseKeyMode of ['inline', 'environment'])
      assert.throws(() => buildKeyUseConfig({ ...base, client, withMuxSense: true, baseUrl, muxSenseKeyMode }, syntheticKey), /Invalid MuxSense baseUrl/)
    for (const client of ['codex', 'claude']) {
      const providerOnly = { ...base, client, baseUrl, muxSenseModel: 'invalid model' }
      assert.equal(keyUseConfigIssue(providerOnly), null)
      assert.doesNotThrow(() => buildKeyUseConfig(providerOnly, syntheticKey))
    }
  }
})

let dialogCase = 0
async function loadDialogActions(rootUrl) {
  const id = dialogCase++
  const stateUrl = dataModule(`export const state = { reveals: 0, copies: [], imports: [], id: ${id} }`)
  const keyApiUrl = dataModule(`import { state } from '${stateUrl}'; export async function revealApiKey() { state.reveals++; return { plaintextKey: ${JSON.stringify(syntheticKey)}, claudePublicUrl: 'https://example.test/claude' } }; export const getKeyUsageConfig = revealApiKey`)
  const clipboardUrl = dataModule(`import { state } from '${stateUrl}'; export async function copyKeyText(text) { state.copies.push(text); return true }`)
  const dialogSource = await readFile(new URL('../src/domain/key/KeyUseDialog.vue', import.meta.url), 'utf8')
  const script = dialogSource.match(/<script setup lang="ts">([\s\S]*?)<\/script>/)[1]
  const props = 'function defineProps() { return { self: { name: "Synthetic", providerKinds: ["openai"] } } }; function defineEmits() { return () => {} };'
  const vueMock = dataModule('export const ref = value => ({ value }); export const computed = read => ({ get value() { return read() } }); export const watch = () => {}; export const onScopeDispose = () => {}')
  const providerMock = dataModule(`export { buildCodexCcSwitchImportDeeplink, buildClaudeCcSwitchImportDeeplink } from '${clientUrl}'; export const resolveServiceRootUrl = () => ${JSON.stringify(rootUrl)}`)
  const component = await import(sourceUrl(`${props}\n${script}\nexport { client, withMuxSense, muxSenseModel, muxSenseFormat, muxSenseKeyMode, configIssue, preview, useSecret, error };`, {
    vue: vueMock, '@/api/modules/keys': keyApiUrl, '@/api/modules/key-usage': keyApiUrl,
    './copyKeyText': clipboardUrl, './keyUseConfig': keyUseUrl,
    '@/api/request': dataModule('export default async () => ({ publicUrl: "https://example.test/claude" })'),
    '@/composables/useToast': dataModule('export const useToast = () => ({ push() {} })'),
    '@/utils/errors': dataModule('export const operationError = cause => cause.message'),
    '@/utils/client': providerMock, '@/i18n': mocks['@/i18n'],
  }))
  return { component, state: (await import(stateUrl)).state }
}

test('actual dialog copy actions reject invalid MCP config before reading keys or writing clipboard', async () => {
  const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window')
  try {
    globalThis.window = { location: { href: '' } }
    for (const rootUrl of ['https://gateway.example.test', 'ftp://gateway.example.test'])
      for (const client of ['codex', 'muxsense']) for (const format of ['codex', 'json']) for (const mode of ['inline', 'environment']) {
        const { component: ui, state } = await loadDialogActions(rootUrl)
        ui.client.value = client
        ui.withMuxSense.value = true
        ui.muxSenseFormat.value = format
        ui.muxSenseKeyMode.value = mode
        ui.muxSenseModel.value = rootUrl.startsWith('https:') ? 'invalid model' : 'valid/alias:test'
        assert.equal(ui.configIssue.value, rootUrl.startsWith('https:') ? 'model' : 'baseUrl')
        assert.equal(ui.preview.value, '')
        await ui.useSecret('config')
        assert.equal(state.reveals, 0)
        assert.equal(state.copies.length, 0)
        assert.equal(ui.error.value, rootUrl.startsWith('https:') ? 'console.key.mcpInvalidModel' : 'console.key.mcpInvalidBaseUrl')
        if (client === 'codex') {
          await ui.useSecret('import')
          assert.equal(state.reveals, 1)
          const imported = new URL(window.location.href)
          assert.ok(!Buffer.from(imported.searchParams.get('config'), 'base64').toString('utf8').includes('muxsense'))
        }
      }
    for (const rootUrl of ['http://gateway.example.test', 'http://10.0.0.1', 'http://localhost:8080', 'http://127.0.0.1:8080', 'http://[::1]:8080']) {
      const { component: ui, state } = await loadDialogActions(rootUrl)
      ui.client.value = 'codex'
      ui.withMuxSense.value = true
      ui.muxSenseModel.value = 'vendor/model:alias'
      await ui.useSecret('config')
      assert.equal(state.reveals, 1)
      assert.equal(state.copies.length, 1)
      assert.ok(state.copies[0].includes('GATEWAY_MODEL = "vendor/model:alias"'))
      assert.ok(!ui.preview.value.includes(JSON.stringify(syntheticKey)))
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

test('localized warnings are literal messages and both languages have matching keys', async () => {
  const zh = JSON.parse(await readFile(new URL('../src/i18n/zh-CN/console.json', import.meta.url), 'utf8')).console.key
  const en = JSON.parse(await readFile(new URL('../src/i18n/en/console.json', import.meta.url), 'utf8')).console.key
  assert.deepEqual(Object.keys(zh).sort(), Object.keys(en).sort())
  for (const messages of [zh, en]) {
    assert.ok(messages.mcpInlineWarning.includes('Client Key'))
    assert.ok(!messages.mcpJsonEnvironmentHint.includes('{'))
  }
})
