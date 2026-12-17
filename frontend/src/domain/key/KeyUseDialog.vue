<script setup lang="ts">
import { Copy, ExternalLink } from '@lucide/vue'
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UNotice, USegmented, USwitch } from '@/ui'
import type { ApiKey } from '@/api/modules/keys'
import { revealApiKey } from '@/api/modules/keys'
import { copyKeyText } from './copyKeyText'
import { getKeyUsageConfig } from '@/api/modules/key-usage'
import request from '@/api/request'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { buildClaudeConfig, buildCodexConfig, buildCodexCcSwitchImportDeeplink, buildClaudeCcSwitchImportDeeplink, resolveServiceRootUrl } from '@/utils/client'
import { t } from '@/i18n'

const props = defineProps<{ keyItem?: ApiKey | null, self?: { name: string, providerKinds: string[] } | null }>()
const target = computed(() => props.keyItem ?? props.self)
const emit = defineEmits<{ close: [] }>()
const toast = useToast()
const client = ref('codex'), os = ref('unix'), ws = ref(false), codexLogin = ref(true)
const isCodexLogin = computed(() => client.value === 'codex' && codexLogin.value)
const error = ref(''), busy = ref(false), claudePublicUrl = ref('')
let controller: AbortController | undefined
// 配置入口不代表授权；两种客户端始终可选，实际请求仍由后端按 Key 准入。
const clients = [{ label: 'Codex', value: 'codex' }, { label: 'Claude Code', value: 'claude' }]
watch(() => props.keyItem?.id ?? (props.self ? 'self' : null), () => {
  controller?.abort(); busy.value = false; error.value = ''; claudePublicUrl.value = ''
  client.value = 'codex'; os.value = 'unix'; ws.value = false; codexLogin.value = true
})
onScopeDispose(() => controller?.abort())
const path = computed(() => {
  const relative = client.value === 'codex' ? '.codex/config.toml' : '.claude/settings.json'
  return os.value === 'windows' ? '%USERPROFILE%\\' + relative.replaceAll('/', '\\') : '~/' + relative
})
const baseUrl = resolveServiceRootUrl() + '/v1'
const codexOptions = computed(() => ({ baseUrl, websocketEnabled: ws.value, requiresOpenaiAuth: codexLogin.value }))
const claudeBaseUrl = computed(() => import.meta.env.DEV ? resolveServiceRootUrl() + '/claude' : claudePublicUrl.value || resolveServiceRootUrl() + '/claude')
function configuration(secret: string) {
  return client.value === 'codex' ? buildCodexConfig({ apiKey: secret, ...codexOptions.value })
    : buildClaudeConfig({ apiKey: secret, baseUrl: claudeBaseUrl.value })
}
const preview = computed(() => configuration('••••••••'))
async function copyText(text: string, signal: AbortSignal) {
  const copied = await copyKeyText(text)
  if (signal.aborted) return
  if (copied) toast.push(t('console.copied'), 'success')
  else error.value = t('console.key.copyFailed')
}
async function useSecret(action: 'secret' | 'config' | 'import') {
  if (!target.value || busy.value) return
  const item = target.value
  controller?.abort(); controller = new AbortController()
  const signal = controller.signal
  busy.value = true; error.value = ''
  try {
    // 登录模式的 TOML 不含密钥；CC Switch 导入仍需单独提供密钥和用量脚本。
    if (action === 'config' && isCodexLogin.value) {
      await copyText(preview.value, signal)
      return
    }
    // 明文仅在明确复制或导入的意图内读取；不写列表、响应式预览或本地存储。
    const result = props.keyItem ? await revealApiKey(props.keyItem.id, { signal, silent: true })
      : await getKeyUsageConfig({ signal, silent: true })
    if (signal.aborted) return
    if ('claudePublicUrl' in result) claudePublicUrl.value = result.claudePublicUrl.trim()
    else if (action !== 'secret' && client.value === 'claude') {
      const settings = await request<{ publicUrl: string }>({ url: '/api/admin/claude/settings', method: 'GET', signal, silent: true })
      if (signal.aborted) return
      claudePublicUrl.value = settings.publicUrl.trim()
    }
    if (signal.aborted) return
    if (action === 'import') {
      window.location.href = client.value === 'codex'
        ? buildCodexCcSwitchImportDeeplink({ apiKey: result.plaintextKey, ...codexOptions.value, providerName: item.name })
        : buildClaudeCcSwitchImportDeeplink({ apiKey: result.plaintextKey, baseUrl: claudeBaseUrl.value, providerName: item.name, usageBaseUrl: baseUrl })
      toast.push(t('console.key.importOpened'), 'info')
    } else {
      await copyText(action === 'secret' ? result.plaintextKey : configuration(result.plaintextKey), signal)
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
        <UField :label="t('console.key.client')"><USegmented v-model="client" :disabled="busy" :options="clients" :aria-label="t('console.key.client')" /></UField>
        <UField :label="t('console.key.system')"><USegmented v-model="os" :disabled="busy" :options="[{ label: 'macOS / Linux', value: 'unix' }, { label: 'Windows', value: 'windows' }]" :aria-label="t('console.key.system')" /></UField>
        <UField :label="t('console.key.v07a362f031')" :hint="t(client === 'codex' ? 'console.key.wsHint' : 'console.key.wsCodexOnly')"><USwitch v-model="ws" :label="t('console.key.v07a362f031')" :disabled="client !== 'codex' || busy" /></UField>
        <UField v-if="client === 'codex'" :label="t('console.key.codexLogin')" :hint="t('console.key.codexLoginHint')"><USwitch v-model="codexLogin" :label="t('console.key.codexLogin')" :disabled="busy" /></UField>
      </UFormGrid>
      <div class="ku__path faint">{{ t('console.key.v1d27f02ed2') }} <code class="mono">{{ path }}</code><span>{{ t(isCodexLogin ? 'console.key.codexLoginCopyHint' : 'console.key.maskedHint') }}</span></div>
      <pre class="ku__code mono">{{ preview }}</pre>
    </div>
    <template #footer>
      <UButton :disabled="busy" @click="useSecret('import')"><template #icon><ExternalLink :size="14" /></template>{{ t('console.key.importClient') }}</UButton>
      <UButton variant="primary" :loading="busy" @click="useSecret('config')"><template #icon><Copy :size="14" /></template>{{ t('console.key.copyConfig') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
.ku { display: grid; gap: var(--space-3); }
.ku__code { margin: 0; padding: var(--space-3); white-space: pre-wrap; word-break: break-all; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.ku__path { display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--space-2) var(--space-3); font-size: var(--fs-hint); }
.ku__path span { margin-left: auto; }
</style>
