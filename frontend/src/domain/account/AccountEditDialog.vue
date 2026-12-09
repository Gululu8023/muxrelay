<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import DirectorySelect from '@/domain/shared/DirectorySelect.vue'
import { accountDraft, accountSettings } from './settings'
import type { Account, ApiKeyConfiguration } from '@/api/modules/accounts'
import { getAccountDetail, updateAccount } from '@/api/modules/accounts'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { t, formatDate } from '@/i18n'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const draft = ref(accountDraft()), expected = ref(''), baseUrl = ref(''), secret = ref('')
const transport = ref<ApiKeyConfiguration['transport']>('http'), busy = ref(false), loading = ref(false)
const error = ref(''), conflict = ref(false), unknown = ref(false)
const latest = ref<Awaited<ReturnType<typeof getAccountDetail>> | null>(null)
let savedConfiguration: Record<string, unknown> | undefined
let controller = new AbortController()
const isOpenAi = computed(() => props.account?.provider === 'openai')
const isApiKey = computed(() => props.account?.authenticationKind === 'api_key')
function fill(value: Awaited<ReturnType<typeof getAccountDetail>>) {
  draft.value = accountDraft(value.account); expected.value = value.account.updatedAt
  const config = value.credentialConfiguration
  savedConfiguration = config
  baseUrl.value = typeof config?.base_url === 'string' ? config.base_url : ''
  transport.value = config?.transport === 'prefer_websocket' ? 'prefer_websocket' : 'http'
  secret.value = ''
}
async function read(reconcile = false) {
  if (!props.account) return
  const signal = controller.signal; loading.value = true
  try { const value = await getAccountDetail({ accountId: props.account.id }, { signal, silent: true });
    if (value.account.provider === 'openai' && (!['http', 'prefer_websocket'].includes(String(value.credentialConfiguration?.transport)) || (value.account.authenticationKind === 'api_key' && typeof value.credentialConfiguration?.base_url !== 'string'))) throw new ApiError(t('console.account.configurationUnavailable'), 502)
    if (!signal.aborted) { if (reconcile) latest.value = value; else fill(value) } }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
watch(() => props.account, account => {
  controller.abort(); controller = new AbortController()
  busy.value = false; loading.value = false; error.value = ''; conflict.value = false; unknown.value = false
  latest.value = null; secret.value = ''; expected.value = ''; savedConfiguration = undefined
  if (account) { draft.value = accountDraft(account); void read() }
}, { immediate: true })
onScopeDispose(() => { controller.abort(); secret.value = '' })
function reconcile(keep: boolean) {
  if (!latest.value) return
  if (keep) { expected.value = latest.value.account.updatedAt; savedConfiguration = latest.value.credentialConfiguration }
  else fill(latest.value)
  latest.value = null; conflict.value = false; unknown.value = false; error.value = ''
}
async function save() {
  if (!props.account || busy.value || !expected.value || conflict.value || unknown.value) return
  let settings
  try { settings = accountSettings(draft.value) }
  catch (cause) { error.value = (cause as Error).message; return }
  busy.value = true; error.value = ''
  const signal = controller.signal
  try {
    // connection 会触发凭据 revision 与状态更新；普通资料修改不能提交未改动的连接配置。
    // 冲突核对后以最新服务端配置比较，保留草稿不代表沿用旧版本基线。
    const connectionChanged = isOpenAi.value && (transport.value !== savedConfiguration?.transport
      || (isApiKey.value && (baseUrl.value.trim() !== savedConfiguration?.base_url || !!secret.value)))
    await updateAccount({ ...settings, accountId: props.account.id, expectedUpdatedAt: expected.value,
      ...(draft.value.proxyId ? { outboundProxyId: draft.value.proxyId } : { outboundProxyUrl: '' }),
      ...(connectionChanged ? { connection: { transport: transport.value, ...(isApiKey.value ? { baseUrl: baseUrl.value.trim(), apiKey: secret.value || undefined } : {}) } } : {}),
    }, { signal, silent: true })
    if (signal.aborted) return
    secret.value = ''; emit('saved'); emit('close')
  } catch (cause) {
    if (signal.aborted) return
    error.value = operationError(cause)
    conflict.value = cause instanceof ApiError && cause.status === 409
    unknown.value = !(cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
  } finally { if (!signal.aborted) busy.value = false }
}

function field<K extends keyof typeof draft.value>(key: K) { return computed({ get: () => draft.value[key], set: value => { draft.value[key] = value } }) }
const name = field('name'), notes = field('notes'), maxSlots = field('concurrency'), weight = field('weight'), proxyId = field('proxyId'), accessMode = field('access'), models = field('models'), groups = field('groupIds')
const apiKey = computed({ get: () => secret.value, set: value => { secret.value = value } })
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.edit') + ' · ' + (account?.name ?? '')" size="md" @close="!busy && emit('close')">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UNotice v-if="unknown" tone="warn">{{ t('console.unknownResult') }}</UNotice>
    <div v-if="conflict || unknown">
      <UButton :loading="loading" @click="read(true)">{{ t('console.group.checkLatest') }}</UButton>
      <div v-if="latest"><p>{{ latest.account.name }} · {{ formatDate(latest.account.updatedAt) }}</p><pre>{{ JSON.stringify({ enabled: latest.account.enabled, concurrencyLimit: latest.account.concurrencyLimit, weight: latest.account.weight, modelAccess: latest.account.modelAccess, groups: latest.account.groups, notes: latest.account.notes, outboundProxyId: latest.account.outboundProxyId, connection: { baseUrl: latest.credentialConfiguration?.base_url, transport: latest.credentialConfiguration?.transport } }, null, 2) }}</pre>
        <UNotice v-if="secret" tone="info">{{ t('console.account.secretReconcile') }}</UNotice>
        <UButton @click="reconcile(false)">{{ t('console.group.useLatest') }}</UButton><UButton @click="reconcile(true)">{{ t('console.group.keepDraft') }}</UButton>
      </div>
    </div>
    <UButton v-if="!expected && !loading" @click="read()">{{ t('console.retry') }}</UButton>
    <!-- 独立表单隔离上游凭据与页面筛选；提交仍由原有页脚操作执行。 -->
    <form id="upstream-account-edit" name="upstream-account-edit" class="ae" autocomplete="off" novalidate :inert="busy || loading || !expected || conflict || unknown" @submit.prevent>
      <UFormSection :title="t('console.key.basic')">
        <UFormGrid>
          <UField :label="t('console.guard.ruleFields.name')"><UInput v-model="name" name="upstream-account-name" :aria-label="t('console.guard.ruleFields.name')" /></UField>
          <UField :label="t('console.account.notes')" :hint="t('console.account.notesHint')"><UInput v-model="notes" :placeholder="t('common.v537352400c')" :aria-label="t('console.account.notes')" /></UField>
          <template v-if="isApiKey">
            <UField label="Base URL" :hint="t('console.account.v6c4aaf372d')" span><UInput v-model="baseUrl" name="upstream-account-base-url" type="url" aria-label="Base URL" mono /></UField>
            <UField label="API Key" :hint="t('console.account.v360ebacb03')" span><UInput v-model="apiKey" name="upstream-account-api-key" type="password" autocomplete="new-password" :placeholder="t('console.account.v0ac83d997e')" aria-label="API Key" mono /></UField>
          </template>
        </UFormGrid>
      </UFormSection>

      <UFormSection :title="t('console.account.vb979acb7c7')" :note="t('console.account.v78adbde1fa')">
        <UFormGrid>
          <UField :label="t('common.v99442dfcd4')"><UInput v-model="maxSlots" type="number" :placeholder="t('console.account.vd60669bb26')" :aria-label="t('common.v99442dfcd4')" mono /></UField>
          <UField :label="t('console.account.weight')" :hint="t('console.account.weightHint')"><UInput v-model="weight" type="number" :aria-label="t('console.account.weight')" mono /></UField>
          <UField v-if="isOpenAi" :label="t('console.account.transport')" :hint="isApiKey ? t('console.account.v533547ff00') : t('console.account.v32e6e9e838')">
            <USegmented v-model="transport" :aria-label="t('console.account.transport')" :options="[{ label: 'SSE', value: 'http' }, { label: t('console.account.v39dabf55cc'), value: 'prefer_websocket' }]" />
          </UField>
          <UField :label="t('console.account.proxy')" :hint="t('console.account.v73a5b35fab')"><DirectorySelect v-model="proxyId" kind="proxies" empty-value="" :empty-label="t('console.account.defaultProxy')" :label="t('console.account.proxy')" /></UField>
        </UFormGrid>
      </UFormSection>

      <UFormSection :title="t('console.account.va6b724e09f')">
        <UFormGrid>
          <UField :label="t('console.account.access')" :hint="t('console.account.va4f668eb3f')">
            <USegmented v-model="accessMode" :aria-label="t('console.account.access')" :options="[{ label: t('console.account.all'), value: 'all' }, { label: t('console.account.allowlist'), value: 'allowlist' }, { label: t('console.account.denylist'), value: 'denylist' }]" />
          </UField>
          <UField :label="accessMode === 'denylist' ? t('console.account.v58430834f6') : t('console.account.v879ffefc00')" :hint="t('console.account.v1de2387825')">
            <UInput v-model="models" :disabled="accessMode === 'all'" :placeholder="t('console.account.v5265e80f2e')" :aria-label="t('console.group.models')" mono />
          </UField>
        </UFormGrid>
        <UField :label="t('console.account.v6c49c1f947')" :hint="t('console.account.groupsHint')">
          <GroupPicker v-model="groups" :active="!!account" :known="latest?.account.groups ?? account?.groups" />
        </UField>
      </UFormSection>
    </form>
    <template #footer>
      <UButton :disabled="busy" @click="emit('close')">{{ t('console.cancel') }}</UButton>
      <UButton variant="primary" :loading="busy" :disabled="loading || !expected || conflict || unknown" @click="save">{{ t('console.save') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动；抵消弹窗正文内边距后自己留边 */
.ae { display: grid; gap: var(--space-5); max-height: min(560px, 68vh); overflow: auto; margin: calc(var(--space-4) * -1); padding: var(--space-4); align-content: start; }
.ae > :deep(.u-fs + .u-fs) { margin-top: 0; }
.ae__groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-2); }
.ae__group { display: flex; align-items: center; gap: 8px; height: var(--control-h); padding: 0 var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); font-size: var(--text-sm); cursor: pointer; }
.ae__group.is-on { border-color: var(--accent); background: var(--accent-soft); }
.ae__sw { flex: none; width: 14px; height: 14px; border-radius: 4px; background: color-mix(in srgb, var(--g) 45%, var(--surface)); }
</style>

<style scoped>pre { max-height: 220px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-xs); }</style>
