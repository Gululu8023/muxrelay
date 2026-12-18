<script setup lang="ts">
import { Copy, ExternalLink } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UInput, UNotice, USegmented, USwitch } from '@/ui'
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
const clients = [{ label: 'Codex', value: 'codex' }, { label: 'Claude Code', value: 'claude' }, { label: 'MuxSense MCP', value: 'muxsense' }]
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
}))
const includesMuxSense = computed(() => hasMuxSense(configInput.value))
const inlineMuxSense = computed(() => includesMuxSense.value && muxSenseKeyMode.value === 'inline')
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
  <UDialog :open="!!target" :title="t('console.key.useTitle', { name: target?.name ?? '' })" :description="t('console.key.vb4c13d984d')" size="md" @close="emit('close')">
    <div class="ku">
      <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
      <UFormGrid>
        <UField :label="t('console.key.client')" span><USegmented v-model="client" :disabled="busy" :options="clients" :aria-label="t('console.key.client')" /></UField>
        <UField :label="t('console.key.system')"><USegmented v-model="os" :disabled="busy" :options="[{ label: 'macOS / Linux', value: 'unix' }, { label: 'Windows', value: 'windows' }]" :aria-label="t('console.key.system')" /></UField>
        <UField v-if="client === 'codex'" :label="t('console.key.v07a362f031')" :hint="t('console.key.wsHint')"><USwitch v-model="ws" :label="t('console.key.v07a362f031')" :disabled="busy" /></UField>
        <UField v-if="client === 'codex'" :label="t('console.key.codexLogin')" :hint="t('console.key.codexLoginHint')"><USwitch v-model="codexLogin" :label="t('console.key.codexLogin')" :disabled="busy" /></UField>
        <UField v-if="client === 'codex'" :label="t('console.key.withMuxSense')" :hint="t('console.key.muxSenseHint')"><USwitch v-model="withMuxSense" :label="t('console.key.withMuxSense')" :disabled="busy" /></UField>
        <UField v-if="client === 'muxsense'" :label="t('console.key.mcpFormat')" span><USegmented v-model="muxSenseFormat" :disabled="busy" :options="[{ label: 'Codex (TOML)', value: 'codex' }, { label: 'JSON (mcpServers)', value: 'json' }]" :aria-label="t('console.key.mcpFormat')" /></UField>
        <UField v-if="includesMuxSense" :label="t('console.key.mcpKeyMode')" span><USegmented v-model="muxSenseKeyMode" :disabled="busy" :options="[{ label: t('console.key.mcpKeyInline'), value: 'inline' }, { label: t('console.key.mcpKeyEnvironment'), value: 'environment' }]" :aria-label="t('console.key.mcpKeyMode')" /></UField>
        <UField v-if="includesMuxSense" :label="t('console.key.mcpModel')" :hint="t('console.key.mcpModelHint')" :error="configIssue === 'model' ? configIssueMessage : ''" span><UInput v-model="muxSenseModel" :disabled="busy" placeholder="gpt-6.3-astra" :aria-label="t('console.key.mcpModel')" mono /></UField>
      </UFormGrid>
      <UNotice v-if="configIssue === 'baseUrl'" tone="danger">{{ configIssueMessage }}</UNotice>
      <UNotice v-if="inlineMuxSense" tone="warn">{{ t('console.key.mcpInlineWarning') }}</UNotice>
      <UNotice v-else-if="includesMuxSense">{{ t(client === 'muxsense' && muxSenseFormat === 'json' ? 'console.key.mcpJsonEnvironmentHint' : 'console.key.mcpEnvironmentHint') }}</UNotice>
      <UNotice v-if="client === 'muxsense'">{{ t('console.key.muxSenseHint') }}</UNotice>
      <div class="ku__path faint">{{ t('console.key.v1d27f02ed2') }} <code class="mono">{{ path }}</code><span>{{ t(keyUseConfigNeedsSecret(configInput) ? 'console.key.maskedHint' : isCodexLogin ? 'console.key.codexLoginCopyHint' : 'console.key.mcpNoSecretHint') }}</span></div>
      <pre v-if="!configIssue" class="ku__code mono">{{ preview }}</pre>
    </div>
    <template #footer>
      <UButton v-if="client !== 'muxsense'" :disabled="busy" @click="useSecret('import')"><template #icon><ExternalLink :size="14" /></template>{{ t(includesMuxSense ? 'console.key.importModelOnly' : 'console.key.importClient') }}</UButton>
      <UButton variant="primary" :loading="busy" :disabled="!!configIssue" @click="useSecret('config')"><template #icon><Copy :size="14" /></template>{{ t('console.key.copyConfig') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
.ku { display: grid; gap: var(--space-3); }
.ku__code { margin: 0; padding: var(--space-3); white-space: pre-wrap; word-break: break-all; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.ku__path { display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--space-2) var(--space-3); font-size: var(--fs-hint); }
.ku__path span { margin-left: auto; }
</style>
