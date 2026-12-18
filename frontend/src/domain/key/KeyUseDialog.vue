<script setup lang="ts">
import { Copy, ExternalLink, Info, TriangleAlert } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UInput, UNotice, UPopover, USegmented, USwitch } from '@/ui'
import type { ApiKey } from '@/api/modules/keys'
import { revealApiKey } from '@/api/modules/keys'
import { copyKeyText } from './copyKeyText'
import { getKeyUsageConfig } from '@/api/modules/key-usage'
import request from '@/api/request'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { buildCodexCcSwitchImportDeeplink, buildClaudeCcSwitchImportDeeplink, resolveServiceRootUrl } from '@/utils/client'
import { buildKeyUseConfig, hasMuxSense, keyUseConfigIssue, keyUseConfigNeedsSecret } from './keyUseConfig'
import type { KeyUseClient, KeyUseConfigInput } from './keyUseConfig'
import type { MuxSenseFormat, MuxSenseKeyMode } from '@/utils/muxsense'
import { t } from '@/i18n'

const props = defineProps<{ keyItem?: ApiKey | null, self?: { name: string, providerKinds: string[] } | null }>()
const target = computed(() => props.keyItem ?? props.self)
const emit = defineEmits<{ close: [] }>()
const toast = useToast()
const client = ref<KeyUseClient>('codex'), os = ref('unix'), ws = ref(false), codexLogin = ref(true)
const withMuxSense = ref(false), muxSenseFormat = ref<MuxSenseFormat>('codex'), muxSenseKeyMode = ref<MuxSenseKeyMode>('inline'), muxSenseModel = ref('')
const isCodexLogin = computed(() => client.value === 'codex' && codexLogin.value)
const error = ref(''), busy = ref(false), claudePublicUrl = ref('')
let controller: AbortController | undefined
// 配置入口不代表授权；实际请求仍由后端按 Key 准入。
const clients = [{ label: 'Codex', value: 'codex' }, { label: 'Claude Code', value: 'claude' }, { label: 'MuxSense', value: 'muxsense' }]
watch(() => props.keyItem?.id ?? (props.self ? 'self' : null), () => {
  controller?.abort(); busy.value = false; error.value = ''; claudePublicUrl.value = ''
  client.value = 'codex'; os.value = 'unix'; ws.value = false; codexLogin.value = true
  withMuxSense.value = false; muxSenseFormat.value = 'codex'; muxSenseKeyMode.value = 'inline'; muxSenseModel.value = ''
})
onScopeDispose(() => controller?.abort())
const path = computed(() => {
  if (client.value === 'muxsense' && muxSenseFormat.value === 'json') return t('console.key.mcpJsonPath')
  const relative = client.value !== 'claude' ? '.codex/config.toml' : '.claude/settings.json'
  return os.value === 'windows' ? '%USERPROFILE%\\' + relative.replaceAll('/', '\\') : '~/' + relative
})
const baseUrl = resolveServiceRootUrl() + '/v1'
const codexOptions = computed(() => ({ baseUrl, websocketEnabled: ws.value, requiresOpenaiAuth: codexLogin.value }))
const claudeBaseUrl = computed(() => import.meta.env.DEV ? resolveServiceRootUrl() + '/claude' : claudePublicUrl.value || resolveServiceRootUrl() + '/claude')
const configInput = computed<KeyUseConfigInput>(() => ({
  client: client.value, ...codexOptions.value, claudeBaseUrl: claudeBaseUrl.value,
  withMuxSense: withMuxSense.value, muxSenseFormat: muxSenseFormat.value,
  muxSenseKeyMode: muxSenseKeyMode.value, windows: os.value === 'windows', muxSenseModel: muxSenseModel.value,
  muxSenseNote: t('console.key.muxSenseHint'), muxSenseEnvNote: t('console.key.mcpEnvComment'),
}))
const includesMuxSense = computed(() => hasMuxSense(configInput.value))
// 预览标题栏用一行说明复制内容里密钥的去向；环境变量的设置方法写在 TOML 注释里，JSON 无法注释才放进 ⓘ。
const keyStatus = computed(() => {
  if (keyUseConfigNeedsSecret(configInput.value)) {
    const detail = client.value === 'muxsense' ? ''
      : isCodexLogin.value ? 'console.key.mcpInlineWarning' : 'console.key.maskedHint'
    return { warn: true, text: t('console.key.keyStatusPlain'), detail: detail && t(detail) }
  }
  if (client.value === 'muxsense') {
    return { warn: false, text: t('console.key.keyStatusEnv'), detail: muxSenseFormat.value === 'json' ? t('console.key.mcpJsonEnvironmentHint') : '' }
  }
  return { warn: false, text: t('console.key.keyStatusNone'), detail: '' }
})
const configIssue = computed(() => keyUseConfigIssue(configInput.value))
const configIssueMessage = computed(() => configIssue.value ? t(configIssue.value === 'model' ? 'console.key.mcpInvalidModel' : 'console.key.mcpInvalidBaseUrl') : '')
// 预览永远只用遮挡值，明文不进入响应式状态或 DOM。
const preview = computed(() => configIssue.value ? '' : buildKeyUseConfig(configInput.value, '••••••••'))
async function copyText(text: string, signal: AbortSignal) {
  const copied = await copyKeyText(text)
  if (signal.aborted) return
  if (copied) toast.push(t('console.copied'), 'success')
  else error.value = t('console.key.copyFailed')
}
async function useSecret(action: 'config' | 'import') {
  if (!target.value || busy.value) return
  if (action === 'import' && client.value === 'muxsense') return
  const item = target.value
  // 固定本次操作的选项，避免异步读取后跨配置拼接。
  const input = { ...configInput.value }
  // MCP 启动参数不合法时先阻止复制，不为无效配置读取明文；Provider 导入不受影响。
  if (action === 'config' && keyUseConfigIssue(input)) {
    error.value = configIssueMessage.value
    return
  }
  controller?.abort(); controller = new AbortController()
  const signal = controller.signal
  busy.value = true; error.value = ''
  try {
    if (action === 'config' && !keyUseConfigNeedsSecret(input)) {
      await copyText(buildKeyUseConfig(input, ''), signal)
      return
    }
    // 明文仅在明确复制或导入的意图内读取；不写列表、响应式预览或本地存储。
    const result = props.keyItem ? await revealApiKey(props.keyItem.id, { signal, silent: true })
      : await getKeyUsageConfig({ signal, silent: true })
    if (signal.aborted) return
    if ('claudePublicUrl' in result) claudePublicUrl.value = result.claudePublicUrl.trim()
    else if (input.client === 'claude') {
      const settings = await request<{ publicUrl: string }>({ url: '/api/admin/claude/settings', method: 'GET', signal, silent: true })
      if (signal.aborted) return
      claudePublicUrl.value = settings.publicUrl.trim()
    }
    if (signal.aborted) return
    input.claudeBaseUrl = claudeBaseUrl.value
    if (action === 'import') {
      // CC Switch 仅导入现有 Provider，MCP 配置通过复制单独交付。
      window.location.href = input.client === 'codex'
        ? buildCodexCcSwitchImportDeeplink({ apiKey: result.plaintextKey, baseUrl: input.baseUrl, websocketEnabled: input.websocketEnabled, requiresOpenaiAuth: input.requiresOpenaiAuth, providerName: item.name })
        : buildClaudeCcSwitchImportDeeplink({ apiKey: result.plaintextKey, baseUrl: input.claudeBaseUrl, providerName: item.name, usageBaseUrl: baseUrl })
      toast.push(t('console.key.importOpened'), 'info')
    } else {
      await copyText(buildKeyUseConfig(input, result.plaintextKey), signal)
    }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <UDialog :open="!!target" :title="t('console.key.useTitle', { name: target?.name ?? '' })" :description="t(client === 'muxsense' ? 'console.key.useDescCopyOnly' : 'console.key.vb4c13d984d')" size="md" stable @close="emit('close')">
    <div class="ku">
      <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
      <UFormGrid>
        <UField :label="t('console.key.client')"><USegmented v-model="client" :disabled="busy" :options="clients" :aria-label="t('console.key.client')" /></UField>
        <UField :label="t('console.key.system')"><USegmented v-model="os" :disabled="busy" :options="[{ label: 'macOS / Linux', value: 'unix' }, { label: 'Windows', value: 'windows' }]" :aria-label="t('console.key.system')" /></UField>
        <UField v-if="client !== 'muxsense'" :label="t('console.key.v07a362f031')" :hint="t(client === 'codex' ? 'console.key.wsHint' : 'console.key.wsCodexOnly')"><USwitch v-model="ws" :label="t('console.key.v07a362f031')" :disabled="client !== 'codex' || busy" /></UField>
        <UField v-if="client === 'codex'" :label="t('console.key.codexLogin')" :hint="t('console.key.codexLoginHint')"><USwitch v-model="codexLogin" :label="t('console.key.codexLogin')" :disabled="busy" /></UField>
      </UFormGrid>
      <!-- Codex 页里开关和 MuxSense 选项同在一个区块，表明只作用于附加的 MCP 配置 -->
      <div v-if="client !== 'claude'" :class="client === 'codex' ? 'ku__sub' : 'ku__flat'">
        <div v-if="client === 'codex'" class="ku__subhead">
          <span class="ku__subtitle">MuxSense MCP</span>
          <UPopover>
            <template #trigger><span class="ku__tip" role="img" :aria-label="t('console.key.muxSenseHint')"><Info :size="13" /></span></template>
            <p class="ku__tipbody">{{ t('console.key.muxSenseHint') }}</p>
          </UPopover>
          <USwitch v-model="withMuxSense" class="ku__subswitch" :label="t('console.key.withMuxSense')" :disabled="busy" />
        </div>
        <UFormGrid v-if="includesMuxSense">
          <UField v-if="client === 'muxsense'" :label="t('console.key.mcpFormat')"><USegmented v-model="muxSenseFormat" :disabled="busy" :options="[{ label: 'Codex (TOML)', value: 'codex' }, { label: 'JSON (mcpServers)', value: 'json' }]" :aria-label="t('console.key.mcpFormat')" /></UField>
          <UField :label="t('console.key.mcpKeyMode')"><USegmented v-model="muxSenseKeyMode" :disabled="busy" :options="[{ label: t('console.key.mcpKeyInline'), value: 'inline' }, { label: t('console.key.mcpKeyEnvironment'), value: 'environment' }]" :aria-label="t('console.key.mcpKeyMode')" /></UField>
          <UField :label="t('console.key.mcpModel')" :hint="t('console.key.mcpModelHint')" :error="configIssue === 'model' ? configIssueMessage : ''" :span="client === 'muxsense'"><UInput v-model="muxSenseModel" :disabled="busy" placeholder="gpt-6.3-astra" :aria-label="t('console.key.mcpModel')" mono /></UField>
        </UFormGrid>
      </div>
      <UNotice v-if="configIssue === 'baseUrl'" tone="danger">{{ configIssueMessage }}</UNotice>
      <section v-if="!configIssue" class="ku__file">
        <header class="ku__filehead">
          <span class="faint">{{ t('console.key.v1d27f02ed2') }}</span>
          <code class="mono ku__filepath">{{ path }}</code>
          <span class="ku__status" :class="{ 'is-warn': keyStatus.warn }">
            <TriangleAlert v-if="keyStatus.warn" :size="13" />{{ keyStatus.text }}
            <UPopover v-if="keyStatus.detail">
              <template #trigger><span class="ku__tip" role="img" :aria-label="keyStatus.detail"><Info :size="13" /></span></template>
              <p class="ku__tipbody">{{ keyStatus.detail }}</p>
            </UPopover>
          </span>
        </header>
        <pre class="ku__code mono">{{ preview }}</pre>
      </section>
    </div>
    <template #footer>
      <UButton v-if="client !== 'muxsense'" :disabled="busy" @click="useSecret('import')"><template #icon><ExternalLink :size="14" /></template>{{ t(includesMuxSense ? 'console.key.importModelOnly' : 'console.key.importClient') }}</UButton>
      <UButton variant="primary" :loading="busy" :disabled="!!configIssue" @click="useSecret('config')"><template #icon><Copy :size="14" /></template>{{ t('console.key.copyConfig') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 弹窗固定高度：选项区按内容排布，预览填满剩余高度并在内部滚动，切换选项时外框和按钮不跳动 */
.ku { height: 100%; display: flex; flex-direction: column; gap: var(--space-3); }
.ku__sub { display: grid; gap: var(--space-3); padding: var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); }
/* 无边框时与上方表单网格保持同样的行距 */
.ku__flat { margin-top: calc(var(--space-4) - var(--space-3)); }
.ku__subhead { display: flex; align-items: center; gap: 6px; }
.ku__subtitle { font-size: var(--text-sm); font-weight: 600; color: var(--text); }
.ku__subswitch { margin-left: auto; }
.ku__tip { display: inline-flex; color: var(--text-3); cursor: pointer; }
.ku__tip:hover { color: var(--text-2); }
.ku__tipbody { margin: 0; max-width: 260px; font-size: var(--text-sm); line-height: 1.5; color: var(--text-2); }
.ku__file { flex: 1; min-height: 160px; display: flex; flex-direction: column; background: var(--surface-2); border-radius: var(--radius-md); }
.ku__filehead { flex: none; display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) var(--space-3); border-bottom: 1px solid var(--line); font-size: var(--fs-hint); }
.ku__filepath { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ku__status { flex: none; margin-left: auto; display: inline-flex; align-items: center; gap: 4px; color: var(--text-3); }
.ku__status.is-warn { color: var(--warn); }
.ku__code { flex: 1; min-height: 0; margin: 0; padding: var(--space-3); overflow: auto; white-space: pre-wrap; word-break: break-all; font-size: var(--text-xs); }
</style>
