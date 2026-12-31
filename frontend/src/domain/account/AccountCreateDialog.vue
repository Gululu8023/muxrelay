<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UIconButton, UInput, USegmented, USwitch } from '@/ui'
import { Copy, ExternalLink, LayoutGrid, RefreshCw } from '@lucide/vue'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import DirectorySelect from '@/domain/shared/DirectorySelect.vue'
import { useToast } from '@/composables/useToast'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { accountDraft, accountSettings } from './settings'
import { accountImportBatches, accountImportDocuments, mixedImportDocuments } from './import'
import { createAccountImportTask, startAccountOAuth, completeAccountOAuth } from '@/api/modules/accounts'
import type { Account, AccountImportParam, AccountOAuthStartResponse } from '@/api/modules/accounts'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { copyToClipboard } from '@/utils/clipboard'
import { t } from '@/i18n'
const props = defineProps<{ open: boolean, reauth?: Account | null }>()
const emit = defineEmits<{ close: [], saved: [], imported: [taskId: string] }>()
type Provider = 'openai' | 'anthropic'
type Method = 'oauth' | 'api_key' | 'at' | 'rt' | 'file'
const provider = ref('openai'), method = ref<Method>('oauth'), mixed = ref(false)
const draft = ref(accountDraft()), input = ref(''), baseUrl = ref(''), secret = ref(''), callback = ref('')
const transport = ref<'http' | 'prefer_websocket'>('http'), flow = ref<AccountOAuthStartResponse | null>(null)
const busy = ref(false), error = ref(''), uncertain = ref(false), queueLocked = ref(false)
let queue: { id: string, items: AccountImportParam[], createdAt: number }[] = []
let controller = new AbortController()
const providers = ['openai', 'anthropic']

const title = computed(() => props.reauth ? t('console.account.reauth') : t('console.account.create'))
function clearInputs() { input.value = ''; secret.value = ''; callback.value = ''; queue = [] }
// 账号设置先填写，再提交凭据；切换步骤不重建提交 ID 或重放未知结果。
const step = ref<'settings' | 'import'>('settings'), target = ref<'batch' | Provider>('openai'), modelMode = ref<'keep' | 'all' | 'allow' | 'deny'>('keep')
const toast = useToast()
function field<K extends keyof typeof draft.value>(key: K) { return computed({ get: () => draft.value[key], set: value => { draft.value[key] = value } }) }
const name = field('name'), notes = field('notes'), concurrency = field('concurrency'), weight = field('weight'), proxyId = field('proxyId'), scheduling = field('enabled'), modelList = field('models'), groupsPicked = field('groupIds')
const tokens = computed({ get: () => input.value, set: value => { input.value = value } }), fileText = tokens
const authLink = computed(() => flow.value?.authorizationUrl ?? '')
const nameDisabled = computed(() => target.value === 'batch')
const size = computed(() => step.value === 'settings' ? 'lg' as const : 'md' as const)
const methodKey = (value: Method) => ({ oauth: 'oauth', api_key: 'api_key', at: 'access_token', rt: 'refresh_token', file: 'json' })[value]
const methodOptions = computed(() => (target.value === 'batch' ? ['file'] as Method[] : target.value === 'anthropic' ? ['oauth', 'file'] as Method[] : ['oauth','api_key','at','rt','file'] as Method[]).map(value => ({ value, label: t('console.account.methodLabel.' + methodKey(value)) })))
const methodDesc = computed(() => t('console.account.prototype.methodDescription.' + (target.value === 'batch' ? 'batch' : method.value)))
const TARGETS = computed(() => [{ label: t('console.account.mixed'), value: 'batch' }, { label: 'Codex', value: 'openai' }, { label: 'Claude', value: 'anthropic' }])
const MODEL_MODES = computed(() => ['keep','all','allow','deny'].map(value => ({ value, label: t('console.account.prototype.modelMode.' + value) })))
const concurrencyError = computed(() => concurrency.value && (!/^\d+$/.test(concurrency.value) || Number(concurrency.value) < 1 || Number(concurrency.value) > 4294967295) ? t('console.account.schedulingInvalid') : '')
const weightError = computed(() => !/^\d+$/.test(weight.value) || Number(weight.value) < 1 || Number(weight.value) > 100 ? t('console.account.schedulingInvalid') : '')
const canContinue = computed(() => !concurrencyError.value && !weightError.value)
const submitLabel = computed(() => uncertain.value || queueLocked.value ? t('console.account.retrySubmission') : method.value === 'oauth' ? t('console.account.completeAuthorization') : t('console.account.submitImport'))
watch(target, value => { provider.value = value === 'batch' ? 'openai' : value; mixed.value = value === 'batch'; method.value = value === 'batch' ? 'file' : 'oauth'; clearInputs(); flow.value = null })
watch(modelMode, value => { draft.value.access = value === 'allow' ? 'allowlist' : value === 'deny' ? 'denylist' : 'all' })
watch(method, () => { if (!queueLocked.value) { clearInputs(); flow.value = null; error.value = ''; uncertain.value = false } })
function next() { try { accountSettings(draft.value); if (canContinue.value) step.value = 'import' } catch (cause) { error.value = (cause as Error).message } }
const genLink = start
// 用户点击时直接打开，避免异步后弹窗被浏览器拦截；断开 opener，授权页无法反向操控管理后台。
function openLink() { window.open(authLink.value, '_blank', 'noopener,noreferrer') }
async function copyLink() {
  if (await copyToClipboard(authLink.value)) toast.push(t('console.copied'), 'success')
  else error.value = t('console.copyFailed')
}
async function dropFile(event: DragEvent) { const file = event.dataTransfer?.files[0]; if (!file) return; const signal = controller.signal; try { const text = await file.text(); if (!signal.aborted) fileText.value = text } catch { if (!signal.aborted) error.value = t('console.account.readFailed') } }

watch(() => props.open, open => {
  controller.abort(); controller = new AbortController(); clearInputs(); flow.value = null; busy.value = false; error.value = ''; uncertain.value = false; queueLocked.value = false
  if (open) { step.value = props.reauth ? 'import' : 'settings'; target.value = (props.reauth?.provider as Provider) ?? 'openai'; modelMode.value = 'keep'; provider.value = props.reauth?.provider ?? 'openai'; method.value = 'oauth'; mixed.value = false; draft.value = accountDraft(); baseUrl.value = ''; transport.value = 'http' }
}, { immediate: true })
onScopeDispose(() => { controller.abort(); clearInputs(); flow.value = null })
async function start() {
  if (busy.value || uncertain.value) return
  busy.value = true; error.value = ''
  const signal = controller.signal
  try {
    const result = await startAccountOAuth({ provider: provider.value, name: props.reauth?.name ?? draft.value.name.trim(), accountId: props.reauth?.id,
      outboundProxyId: props.reauth?.outboundProxyId ?? (draft.value.proxyId || undefined),
    }, { signal, silent: true })
    if (!signal.aborted) { flow.value = result; callback.value = '' }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) busy.value = false }
}
async function submit() {
  if (busy.value) return
  const signal = controller.signal
  error.value = ''
  let settings: ReturnType<typeof accountSettings>
  try {
    settings = accountSettings(draft.value)
    if (modelMode.value === 'keep') delete settings.modelAccess
    if (method.value === 'oauth') {
      if (!flow.value || !callback.value.trim()) throw new Error(t('console.account.callbackRequired'))
      if (Date.parse(flow.value.expiresAt) <= Date.now()) throw new Error(t('console.account.authorizationExpired'))
    } else if (!queue.length) {
      if (method.value === 'api_key' && (!baseUrl.value.trim() || !secret.value.trim() || !draft.value.name.trim())) throw new Error(t('console.account.apiKeyRequired'))
      const documents = method.value === 'api_key'
        ? [{ provider: 'openai', document: { provider: 'openai', authentication_kind: 'api_key', name: draft.value.name.trim(), base_url: baseUrl.value.trim(), api_key: secret.value, transport: transport.value } }]
        : mixed.value ? mixedImportDocuments(input.value) : accountImportDocuments(provider.value, method.value === 'at' ? 'access_token' : method.value === 'rt' ? 'refresh_token' : 'json', input.value)
      if (documents.some(entry => !providers.includes(entry.provider))) throw new Error(t('console.account.import.invalidProvider'))
      queue = accountImportBatches(documents.map(entry => ({ provider: entry.provider, data: entry.document,
        settings: documents.length === 1 ? settings : { ...settings, name: undefined }, outboundProxyId: draft.value.proxyId || undefined,
      }))).map(items => ({ id: crypto.randomUUID(), items, createdAt: Date.now() }))
      queueLocked.value = true
    }
  } catch (cause) { error.value = (cause as Error).message; return }
  busy.value = true
  try {
    if (method.value === 'oauth') {
      // 回调和 flowId 一起重试，沿用服务端授权回执；不重新生成授权流来重放未知结果。
      await completeAccountOAuth({ provider: provider.value, flowId: flow.value!.flowId, callbackUrl: callback.value.trim(), settings: props.reauth ? undefined : settings }, { signal, silent: true })
      if (!signal.aborted) { clearInputs(); flow.value = null; emit('saved'); emit('close') }
    } else {
      while (queue.length) {
        const batch = queue[0]!
        if (Date.now() - batch.createdAt >= 55 * 60 * 1000) { error.value = t('console.account.import.receiptExpired'); return }
        // 同一批未确认的输入使用同一个提交 ID；已确认批次立即释放凭据，不参与重发。
        const task = await createAccountImportTask({ submissionId: batch.id, items: batch.items }, { signal, silent: true })
        if (signal.aborted) return
        batch.items = []; queue.shift(); emit('imported', task.taskId)
      }
      clearInputs(); queueLocked.value = false; emit('saved'); emit('close')
    }
  } catch (cause) {
    if (!signal.aborted) {
      error.value = operationError(cause)
      uncertain.value = !(cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
      if (!uncertain.value && method.value !== 'oauth') { queue = []; queueLocked.value = false }
    }
  } finally { if (!signal.aborted) busy.value = false }
}

</script>
<template>
  <UDialog :open="open" :title="title" :size="size" @close="!busy && emit('close')">
    <template #title-extra>
      <!-- 步骤指示：重新授权只有第 2 步，不显示 -->
      <ol v-if="!reauth" class="ac__steps" :aria-label="t('common.v4ec7d4554d')">
        <li :class="{ 'is-on': step === 'settings', 'is-done': step === 'import' }"><i>1</i>{{ t('console.account.v5ce662ac8d') }}</li>
        <li class="ac__sep" aria-hidden="true" />
        <li :class="{ 'is-on': step === 'import' }"><i>2</i>{{ t('console.theme.import') }}</li>
      </ol>
    </template>

    <!-- 独立表单隔离上游凭据与页面筛选；提交仍由原有页脚操作执行。 -->
    <form id="upstream-account-create" name="upstream-account-create" class="ac" autocomplete="off" novalidate :inert="busy || queueLocked || uncertain" @submit.prevent>
      <!-- 第 1 步：账号设置 -->
      <template v-if="step === 'settings'">
        <UField :label="t('console.account.vdfd43e2096')">
          <USegmented v-model="target" :options="TARGETS" :aria-label="t('console.account.vdfd43e2096')">
            <template #icon="{ option }">
              <LayoutGrid v-if="option.value === 'batch'" :size="14" />
              <ProviderMark v-else :provider="option.value as Provider" :label="false" :size="14" bare />
            </template>
          </USegmented>
        </UField>
        <UFormGrid>
          <UField :label="t('console.requests.fields.accountName')" :hint="nameDisabled ? t('console.account.v4e5c96ae36') : t('console.account.v3b52cf3648')"><UInput v-model="name" name="upstream-account-name" :disabled="nameDisabled" :placeholder="t('console.account.v99393b474b')" :aria-label="t('console.requests.fields.accountName')" /></UField>
          <UField :label="t('console.account.v5ba9ef9687')">
            <USegmented v-model="modelMode" :options="[...MODEL_MODES]" :aria-label="t('console.account.v5ba9ef9687')" />
          </UField>
          <UField :label="t('console.account.v44c5959863')" :error="concurrencyError"><UInput v-model="concurrency" type="number" :placeholder="t('console.account.vd60669bb26')" :aria-label="t('console.account.v44c5959863')" mono /></UField>
          <UField :label="t('console.account.weight')" required :error="weightError" :hint="t('console.account.weightHint')"><UInput v-model="weight" type="number" :aria-label="t('console.account.weight')" mono /></UField>
          <UField :label="t('console.account.proxy')"><DirectorySelect v-model="proxyId" kind="proxies" enabled-only empty-value="" :empty-label="t('console.account.defaultProxy')" :label="t('console.account.proxy')" /></UField>
          <UField :label="t('console.account.vb979acb7c7')">
            <div class="ac__switch"><USwitch v-model="scheduling" :label="t('console.account.v81aa81c9cf')" /><span class="faint">{{ scheduling ? t('console.account.v81aa81c9cf') : t('console.account.v95582176c6') }}</span></div>
          </UField>
          <!-- 白名单 / 黑名单才需要填模型，其余模式置灰保留，切换时高度不变 -->
          <UField :label="t('console.group.models')" span><UInput v-model="modelList" :disabled="modelMode === 'keep' || modelMode === 'all'" :placeholder="t('console.account.vd5fb4aba51')" :aria-label="t('console.group.models')" mono /></UField>
          <UField :label="t('console.account.v6c49c1f947')" span :hint="t('console.account.groupsHint')">
            <GroupPicker v-model="groupsPicked" :active="open" variant="compact" />
          </UField>
          <UField :label="t('console.account.notes')" span><textarea v-model="notes" rows="3" class="ac__area" :placeholder="t('console.account.vd02d882ead')" :aria-label="t('console.account.notes')" /></UField>
        </UFormGrid>
      </template>

      <!-- 第 2 步：导入 -->
      <template v-else>
        <div v-if="reauth" class="ac__who">
          <ProviderMark :provider="reauth.provider" :label="false" :size="26" />
          <!-- 主标题依次取名称、邮箱、账号 ID；只有设置了名称时才另起一行显示邮箱。 -->
          <div><b>{{ reauth.name || reauth.email || reauth.accountId }}</b><span v-if="reauth.name" class="mono faint">{{ reauth.email ?? reauth.accountId }}</span></div>
        </div>
        <USegmented v-if="!reauth" v-model="method" :options="methodOptions" :aria-label="t('console.account.method')" />
        <!-- 唯一的说明行：高度固定，切换方式不改变弹窗高度 -->
        <p class="ac__desc faint">{{ reauth ? t('console.account.ve59f8deca0') : methodDesc }}</p>

        <UFormGrid :columns="1">
          <template v-if="method === 'oauth'">
            <UField :label="t('console.account.v0fa9ab1b5c')">
              <div class="ac__row">
                <UInput :model-value="authLink" readonly :placeholder="t('console.account.v496e33931c')" :aria-label="t('console.account.v0fa9ab1b5c')" mono />
                <UButton v-if="!authLink" @click="genLink">{{ t('console.account.v07cec66c22') }}</UButton>
                <template v-else>
                  <UButton :title="t('console.account.openAuthorization')" @click="openLink"><template #icon><ExternalLink :size="14" /></template>{{ t('console.account.openLink') }}</UButton>
                  <UButton @click="copyLink"><template #icon><Copy :size="14" /></template>{{ t('console.copy') }}</UButton>
                  <UIconButton :label="t('console.auth.regenerate')" @click="genLink"><RefreshCw :size="15" /></UIconButton>
                </template>
              </div>
            </UField>
            <UField :label="t('console.account.callback')" :hint="provider === 'openai' ? t('console.account.v3723efcf65') : t('console.account.vb7f049ffa5')"><UInput v-model="callback" :aria-label="t('console.account.callback')" mono /></UField>
          </template>
          <template v-else-if="method === 'api_key'">
            <UField :label="t('console.requests.fields.accountName')" required><UInput v-model="name" name="upstream-account-name" :aria-label="t('console.requests.fields.accountName')" /></UField>
            <UField label="Base URL" required :hint="t('console.account.v6c4aaf372d')"><UInput v-model="baseUrl" name="upstream-account-base-url" type="url" placeholder="https://api.example.com/v1" aria-label="Base URL" mono /></UField>
            <UField label="API Key" required :hint="t('console.account.vf3160c1817')"><UInput v-model="secret" name="upstream-account-api-key" type="password" autocomplete="new-password" aria-label="API Key" mono /></UField>
          </template>
          <template v-else-if="method === 'at' || method === 'rt'">
            <UField :label="method === 'at' ? t('console.account.v7013328537') : t('console.account.action.refresh')"><textarea v-model="tokens" rows="6" class="mono ac__area" :aria-label="method === 'at' ? t('console.account.v7013328537') : t('console.account.action.refresh')" :placeholder="t('console.account.vb6cd47c503')" /></UField>
          </template>
          <template v-else>
            <UField :label="t('console.account.file')" :hint="target === 'batch' ? t('console.account.va729a27f52') : t('console.account.v6821dc3cbf')">
              <textarea v-model="fileText" @dragover.prevent @drop.prevent="dropFile" rows="8" class="mono ac__area" :aria-label="t('console.account.v895ec5c280')" :placeholder="t('console.account.v3f7af047c3')" />
            </UField>
          </template>
        </UFormGrid>
        <p v-if="error" class="ac__err" role="alert">{{ error }}</p>
        <p v-if="uncertain" class="ac__err" role="alert">{{ t('console.account.import.unknownSubmission') }}</p>
      </template>
    </form>

    <template #footer>
      <UButton v-if="step === 'import' && !reauth" class="ac__prev" :disabled="busy || queueLocked || uncertain" @click="step = 'settings'">{{ t('common.actions.previous') }}</UButton>
      <UButton :disabled="busy" @click="emit('close')">{{ t('console.cancel') }}</UButton>
      <UButton v-if="step === 'settings'" variant="primary" :disabled="!canContinue" @click="next">{{ t('console.account.v7c9691192f') }}</UButton>
      <UButton v-else variant="primary" :loading="busy" @click="submit">{{ submitLabel }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动：切换平台 / 方式 / 模式时弹窗大小不变 */
.ac { display: grid; gap: var(--space-4); align-content: start; height: min(520px, 62vh); overflow: auto; margin: calc(var(--space-4) * -1); padding: var(--space-4); }
.ac__steps { display: inline-flex; align-items: center; gap: 8px; margin: 0 0 0 var(--space-3); padding: 0; list-style: none; font-size: var(--text-sm); font-weight: 500; color: var(--text-3); }
.ac__steps li { display: inline-flex; align-items: center; gap: 6px; }
.ac__steps i { display: grid; place-items: center; width: 18px; height: 18px; border-radius: 50%; background: var(--surface-2); font-style: normal; font-size: var(--text-xs); font-weight: 600; }
.ac__steps .is-on { color: var(--accent-text); }
.ac__steps .is-on i { background: var(--accent); color: var(--accent-contrast); }
.ac__steps .is-done { color: var(--text-2); }
.ac__steps .is-done i { background: var(--accent-soft); color: var(--accent-text); }
.ac__sep { width: 20px; height: 1px; background: var(--line-strong); }
.ac__switch { display: flex; align-items: center; gap: var(--space-3); height: var(--control-h); font-size: var(--text-sm); }
.ac__groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-2); }
.ac__g { display: flex; align-items: center; gap: 8px; min-width: 0; padding: 8px 10px; border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface-2); font-size: var(--text-sm); cursor: pointer; }
.ac__g.is-on { border-color: var(--accent); background: var(--accent-soft); }
/* 分组色块与账号、密钥列表里的分组色块同源：任意取色与表面色混合成柔和色 */
.ac__sw { flex: none; width: 14px; height: 14px; border-radius: 4px; background: color-mix(in srgb, var(--g) 45%, var(--surface)); }
.ac__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-sm); resize: none; }
.ac__who { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-3) var(--space-4); border-radius: var(--radius-md); background: var(--surface-2); }
.ac__who > div { display: grid; line-height: 1.35; }
.ac__who span { font-size: var(--text-xs); }
/* 说明行固定一行高度，文字过长时截断，不因切换方式改变布局 */
.ac__desc { margin: 0; height: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-sm); }
.ac__row { display: flex; gap: var(--space-2); }
.ac__row :deep(.u-input) { flex: 1; }
.ac__err { margin: 0; color: var(--danger); font-size: var(--text-sm); }
.ac__prev { margin-right: auto; }
</style>
