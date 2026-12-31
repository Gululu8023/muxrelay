<script setup lang="ts">
import { Copy, ExternalLink } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UNotice, USegmented, USwitch } from '@/ui'
import type { ApiKey } from '@/api/modules/keys'
import { revealApiKey } from '@/api/modules/keys'
import { copyToClipboard } from '@/utils/clipboard'
import { getKeyUsageConfig } from '@/api/modules/key-usage'
import request from '@/api/request'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { buildCodexCcSwitchImportDeeplink, buildClaudeCcSwitchImportDeeplink, resolveServiceRootUrl } from '@/utils/client'
import { buildKeyUseConfig, hasMuxSense, keyUseConfigIssue } from './keyUseConfig'
import type { KeyUseClient, KeyUseConfigInput } from './keyUseConfig'
import { t } from '@/i18n'

const props = defineProps<{ keyItem?: ApiKey | null, self?: { name: string, providerKinds: string[] } | null }>()
const target = computed(() => props.keyItem ?? props.self)
const emit = defineEmits<{ close: [] }>()
const toast = useToast()
const client = ref<KeyUseClient>('codex'), os = ref('unix'), ws = ref(false)
const withMuxSense = ref(false)
// Claude 不使用这些能力；显示关闭，同时保留切回 Codex 时的选择。
const codexWebsocket = computed({ get: () => client.value === 'codex' && ws.value, set: (value: boolean) => { ws.value = value } })
const codexMuxSense = computed({ get: () => client.value === 'codex' && withMuxSense.value, set: (value: boolean) => { withMuxSense.value = value } })
const error = ref(''), busy = ref(false), claudePublicUrl = ref('')
let controller: AbortController | undefined
// 配置入口不代表授权；实际请求仍由后端按 Key 准入。
const clients = [{ label: 'Codex', value: 'codex' }, { label: 'Claude Code', value: 'claude' }]
watch(() => props.keyItem?.id ?? (props.self ? 'self' : null), () => {
  controller?.abort(); busy.value = false; error.value = ''; claudePublicUrl.value = ''
  client.value = 'codex'; os.value = 'unix'; ws.value = false
  withMuxSense.value = false
})
onScopeDispose(() => controller?.abort())
const path = computed(() => {
  const relative = client.value === 'codex' ? '.codex/config.toml' : '.claude/settings.json'
  return os.value === 'windows' ? '%USERPROFILE%\\' + relative.replaceAll('/', '\\') : '~/' + relative
})
const baseUrl = resolveServiceRootUrl() + '/v1'
const claudeBaseUrl = computed(() => import.meta.env.DEV ? resolveServiceRootUrl() + '/claude' : claudePublicUrl.value || resolveServiceRootUrl() + '/claude')
const configInput = computed<KeyUseConfigInput>(() => ({
  client: client.value, baseUrl, websocketEnabled: codexWebsocket.value, claudeBaseUrl: claudeBaseUrl.value,
  withMuxSense: codexMuxSense.value, muxSenseNote: t('console.key.muxSenseHint'), muxSenseModelNote: t('console.key.mcpModelComment'),
}))
const includesMuxSense = computed(() => hasMuxSense(configInput.value))
const configIssue = computed(() => keyUseConfigIssue(configInput.value))
const configIssueMessage = computed(() => configIssue.value ? t('console.key.mcpInvalidBaseUrl') : '')
// 预览永远只用遮挡值，明文不进入响应式状态或 DOM。
const preview = computed(() => configIssue.value ? '' : buildKeyUseConfig(configInput.value, '••••••••'))
async function copyText(text: string, signal: AbortSignal) {
  const copied = await copyToClipboard(text)
  if (signal.aborted) return
  if (copied) toast.push(t('console.copied'), 'success')
  else error.value = t('console.key.copyFailed')
}
async function useSecret(action: 'config' | 'import') {
  if (!target.value || busy.value) return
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
        ? buildCodexCcSwitchImportDeeplink({ apiKey: result.plaintextKey, baseUrl: input.baseUrl, websocketEnabled: input.websocketEnabled, providerName: item.name })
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
  <UDialog :open="!!target" :title="t('console.key.useTitle', { name: target?.name ?? '' })" :description="t('console.key.vb4c13d984d')" size="md" stable @close="emit('close')">
    <div class="ku">
      <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
      <UFormGrid>
        <UField :label="t('console.key.client')"><USegmented v-model="client" :disabled="busy" :options="clients" :aria-label="t('console.key.client')" /></UField>
        <UField :label="t('console.key.system')"><USegmented v-model="os" :disabled="busy" :options="[{ label: 'macOS / Linux', value: 'unix' }, { label: 'Windows', value: 'windows' }]" :aria-label="t('console.key.system')" /></UField>
        <UField :label="t('console.key.v07a362f031')" :hint="t(client === 'codex' ? 'console.key.wsHint' : 'console.key.wsCodexOnly')"><USwitch v-model="codexWebsocket" :label="t('console.key.v07a362f031')" :disabled="client !== 'codex' || busy" /></UField>
        <!-- 音视频工具由 MuxSense MCP 提供；GATEWAY_MODEL 只用于创建视频时的网关选路与权限校验 -->
        <UField :label="t('console.key.withMuxSense')" :hint="t(client === 'codex' ? 'console.key.muxSenseHint' : 'console.key.wsCodexOnly')"><USwitch v-model="codexMuxSense" :label="t('console.key.withMuxSense')" :disabled="client !== 'codex' || busy" /></UField>
      </UFormGrid>
      <UNotice v-if="configIssue" tone="danger">{{ configIssueMessage }}</UNotice>
      <UNotice v-else tone="warn">{{ t('console.key.maskedHint') }}</UNotice>
      <section v-if="!configIssue" class="ku__file">
        <header class="ku__filehead">
          <span class="faint">{{ t('console.key.v1d27f02ed2') }}</span>
          <code class="mono ku__filepath">{{ path }}</code>
        </header>
        <pre class="ku__code mono">{{ preview }}</pre>
      </section>
    </div>
    <template #footer>
      <UButton :disabled="busy" @click="useSecret('import')"><template #icon><ExternalLink :size="14" /></template>{{ t(includesMuxSense ? 'console.key.importModelOnly' : 'console.key.importClient') }}</UButton>
      <UButton variant="primary" :loading="busy" :disabled="!!configIssue" @click="useSecret('config')"><template #icon><Copy :size="14" /></template>{{ t('console.key.copyConfig') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 弹窗固定高度：选项区按内容排布，预览填满剩余高度并在内部滚动，切换选项时外框和按钮不跳动 */
.ku { height: 100%; display: flex; flex-direction: column; gap: var(--space-3); }
.ku__file { flex: 1; min-height: 160px; display: flex; flex-direction: column; background: var(--surface-2); border-radius: var(--radius-md); }
.ku__filehead { flex: none; display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) var(--space-3); border-bottom: 1px solid var(--line); font-size: var(--fs-hint); }
.ku__filepath { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ku__code { flex: 1; min-height: 0; margin: 0; padding: var(--space-3); overflow: auto; white-space: pre-wrap; word-break: break-all; font-size: var(--text-xs); }
</style>
