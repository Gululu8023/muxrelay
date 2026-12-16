<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import DirectorySelect from '@/domain/shared/DirectorySelect.vue'
import { accountLabel } from './accountLabel'
import { accountDraft, accountSettings } from './settings'
import type { Account, ApiKeyConfiguration } from '@/api/modules/accounts'
import { getAccountDetail, updateAccount } from '@/api/modules/accounts'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
import { useProxyNames } from '@/domain/proxy/useProxyNames'
import type { AccountSettingsDraft } from './settings'
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const draft = ref(accountDraft()), baseUrl = ref(''), secret = ref('')
const transport = ref<ApiKeyConfiguration['transport']>('http'), busy = ref(false), loading = ref(false)
const error = ref(''), issue = ref<'conflict' | 'state' | 'unknown' | null>(null)
type Configuration = ReturnType<typeof configuration>
type Version = { account: Account, config: Configuration }
const baseline = ref<Version | null>(null), latest = ref<Version | null>(null)
const confirmedTarget = ref<string | null>(null)
const targetPending = computed(() => confirmedTarget.value !== null && (!!secret.value || baseUrl.value.trim() !== baseline.value?.config.baseUrl)
  && (!baseUrl.value.trim() || confirmedTarget.value !== baseUrl.value.trim()))
let controller = new AbortController()
const isOpenAi = computed(() => props.account?.provider === 'openai')
const isApiKey = computed(() => props.account?.authenticationKind === 'api_key')
// 只核对实际提交的公开字段。模型名单必须连同允许/拒绝模式一起取舍，否则同一名单可能反转权限。
function configuration(form: AccountSettingsDraft, url: string, kind: ApiKeyConfiguration['transport']) {
  const { modelAccess, ...settings } = accountSettings(form)
  return {
    ...settings, groupIds: settings.groupIds.sort(), proxyId: form.proxyId,
    access: [form.access, ...modelAccess!.models.sort()] as [AccountSettingsDraft['access'], ...string[]],
    baseUrl: url.trim(), transport: kind,
  }
}
function draftConfig() { return configuration(draft.value, baseUrl.value, transport.value) }
function fill(value: Configuration) {
  const [access, ...models] = value.access
  draft.value = { name: value.name ?? '', notes: value.notes ?? '', enabled: value.enabled, concurrency: String(value.concurrencyLimit ?? ''),
    weight: String(value.weight), access, models: models.join(', '), groupIds: [...value.groupIds], proxyId: value.proxyId }
  baseUrl.value = value.baseUrl; transport.value = value.transport
}
const proxyNames = useProxyNames()
const conflictView = computed(() => issue.value !== null)
function versionOf(account: Account): Version {
  const connection = account.credentialConfiguration
  const kind = connection?.transport, url = connection?.base_url
  if (isOpenAi.value && ((kind !== 'http' && kind !== 'prefer_websocket') || (isApiKey.value && (typeof url !== 'string' || !url.trim())))) throw new ApiError(t('console.account.configurationUnavailable'), 502)
  const form = accountDraft(account)
  // 旧式直填代理只有脱敏端点，未改动时省略代理参数，不能把端点当作代理 ID 或清空原绑定。
  if (!form.proxyId && account.outboundProxyEndpoint) form.proxyId = account.outboundProxyEndpoint
  const config = configuration(form, isApiKey.value && typeof url === 'string' ? url : '', kind === 'prefer_websocket' ? kind : 'http')
  return { account, config }
}
async function read(reconcile = false) {
  if (!props.account || loading.value) return
  const signal = controller.signal; loading.value = true; error.value = ''; latest.value = null
  try {
    const { account, credentialConfiguration } = await getAccountDetail({ accountId: props.account.id }, { signal, silent: true })
    if (signal.aborted) return
    const version = versionOf({ ...account, credentialConfiguration })
    // 旧服务端也用 40901 表示版本过期。回读确认版本没变时，保留草稿供修改，避免反复核对相同版本。
    if (reconcile && issue.value === 'state' && baseline.value && version.account.updatedAt === baseline.value.account.updatedAt) {
      issue.value = null
      error.value = t('console.account.updateConflict')
      return
    }
    if (reconcile) latest.value = version
    else rebase(version, version.config)
    return version
  }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
watch(() => props.account, account => {
  controller.abort(); controller = new AbortController()
  busy.value = false; loading.value = false; error.value = ''; issue.value = null
  latest.value = null; baseline.value = null; secret.value = ''; confirmedTarget.value = null; baseUrl.value = ''; transport.value = 'http'
  if (!account) return
  // 列表或外链已提供完整快照。打开时不另读详情，连接和 updatedAt 必须与所选字段来自同一版本。
  try {
    const version = versionOf(JSON.parse(JSON.stringify(account)))
    rebase(version, version.config)
  } catch (cause) { error.value = operationError(cause) }
}, { immediate: true })
onScopeDispose(() => { controller.abort(); secret.value = '' })
function close() { if (!busy.value) { controller.abort(); secret.value = ''; emit('close') } }
const knownGroups = computed(() => [...(latest.value?.account.groups ?? []), ...(baseline.value?.account.groups ?? props.account?.groups ?? [])])
// 分组选择器回传的已选分组：新选的分组可能不在最新版本或原账号里，对比时也要显示名称与颜色
const pickedGroups = ref<Array<{ id: string, name: string, color?: string }>>([])
const ACCESS_MODES = ['all', 'allowlist', 'denylist']
function proxyEndpoint(id: string) {
  return [baseline.value, latest.value].find(version => !version?.account.outboundProxyId && version?.account.outboundProxyEndpoint === id)?.account.outboundProxyEndpoint ?? undefined
}
function format([field]: string[], value: unknown) {
  if (field === 'concurrencyLimit' && value === null) return t('console.account.vd60669bb26')
  if (field === 'groupIds' && Array.isArray(value) && !value.length) return t('console.account.noGroups')
  if (field === 'proxyId' && typeof value === 'string') return value ? proxyEndpoint(value) ?? proxyNames.name(value) : t('console.account.defaultProxy')
  if (field === 'transport') return value === 'prefer_websocket' ? 'WS' : 'SSE'
  if (typeof value === 'string' && value) return value
}
// 多值字段按标签显示：访问范围首项是方式（不限 / 白名单 / 黑名单），其后是模型；分组带颜色
function compareItem([field]: string[], value: unknown) {
  if (typeof value !== 'string') return
  if (field === 'access') return ACCESS_MODES.includes(value) ? { label: t('console.account.' + value) } : { label: value, mono: true }
  if (field === 'groupIds') {
    const group = [...knownGroups.value, ...pickedGroups.value].find(entry => entry.id === value)
    return { label: group?.name ?? value, color: group?.color }
  }
}
const compareLabels = computed(() => ({ name: t('console.guard.ruleFields.name'), notes: t('console.account.notes'), enabled: t('console.key.status'), concurrencyLimit: t('common.v99442dfcd4'), weight: t('console.account.weight'), access: t('console.account.access'), groupIds: t('console.account.v6c49c1f947'), proxyId: t('console.account.proxy'), transport: t('console.account.transport'), baseUrl: 'Base URL' }))
// 对比表回传：已没有待取舍的差异（修改已生效或与最新值相同）时，底栏只给一个完成按钮
const resolved = ref(false)
const merged = computed(() => {
  if (!baseline.value || !latest.value) return null
  const result = mergeConfig(baseline.value.config, draftConfig(), latest.value.config)
  return !secret.value && sameConfig(result, latest.value.config) ? null : result
})
// 新密钥遇到远端地址变更，或要把已有密钥送往其他地址时，必须先确认合并后的具体目标。
const checkTarget = computed(() => isApiKey.value && !!merged.value && !!latest.value && (
  merged.value.baseUrl !== latest.value.config.baseUrl || (!!secret.value && baseline.value?.config.baseUrl !== latest.value.config.baseUrl)
))
function reconcile(keep: boolean) {
  if (!baseline.value || !latest.value || busy.value || loading.value || error.value) return
  if (!keep) { emit('saved'); close(); return }
  if (!merged.value) return
  if (checkTarget.value) confirmedTarget.value = ''
  rebase(latest.value, merged.value)
  issue.value = null; error.value = ''
  void save(true)
}
function rebase(version: Version, values: Configuration) {
  fill(values); baseline.value = version; latest.value = null
}
async function save(confirmed = false) {
  if (!baseline.value || busy.value || loading.value || conflictView.value || targetPending.value) return
  let values
  try { values = draftConfig() }
  catch (cause) { error.value = (cause as Error).message; return }
  if (confirmedTarget.value !== null && !secret.value && sameConfig(values, baseline.value.config)) { emit('saved'); close(); return }
  busy.value = true; error.value = ''
  const signal = controller.signal, apiKey = secret.value
  function update({ account, config }: Version, values: Configuration) {
    // connection 会触发凭据 revision 与状态更新；普通资料修改不能提交未改动的连接配置。
    const { proxyId, access: [mode, ...models], transport, baseUrl, ...settings } = values
    const connectionChanged = isOpenAi.value && (transport !== config.transport || (isApiKey.value && (baseUrl !== config.baseUrl || !!apiKey)))
    return updateAccount({ ...settings, accountId: account.id, expectedUpdatedAt: account.updatedAt, modelAccess: { mode, models },
      ...(proxyId === config.proxyId ? {} : proxyId ? { outboundProxyId: proxyId } : { outboundProxyUrl: '' }),
      ...(connectionChanged ? { connection: { transport, ...(isApiKey.value ? { baseUrl, apiKey: apiKey || undefined } : {}) } } : {}),
    }, { signal, silent: true })
  }
  try {
    const saved = await updateWithMerge({
      signal, confirmed: confirmed || confirmedTarget.value !== null, current: baseline.value, draft: values, config: version => version.config,
      read: () => read(true), update, rebase,
      // 密钥不可回读。既不能自动重发新密钥，也不能把最新版本的密钥自动送往其他地址。
      canMerge: (result, remote) => !apiKey && result.baseUrl === remote.baseUrl,
    })
    if (signal.aborted) return
    if (!saved) { issue.value = 'conflict'; return }
    secret.value = ''; emit('saved'); emit('close')
  } catch (cause) {
    if (signal.aborted || (cause instanceof ApiError && cause.kind === 'cancelled')) return
    if (cause instanceof ApiError && cause.status === 409) issue.value = cause.code === 40901 ? 'state' : 'conflict'
    else if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408) { error.value = operationError(cause); return }
    else issue.value = 'unknown'
    void read(true)
  } finally { if (!signal.aborted) busy.value = false }
}

function field<K extends keyof typeof draft.value>(key: K) { return computed({ get: () => draft.value[key], set: value => { draft.value[key] = value } }) }
const name = field('name'), notes = field('notes'), maxSlots = field('concurrency'), weight = field('weight'), proxyId = field('proxyId'), accessMode = field('access'), models = field('models'), groups = field('groupIds')
const apiKey = computed({ get: () => secret.value, set: value => { secret.value = value } })
</script>
<template>
  <UDialog :open="!!account" :title="t('console.account.edit') + ' · ' + accountLabel(account)" size="md" @close="close">
    <UNotice v-if="error && !conflictView" tone="danger">{{ error }}</UNotice>
    <ReconcilePanel v-if="conflictView" :notice="resolved || (issue === 'state' && !latest) ? undefined : t(issue === 'unknown' ? 'console.reconcile.unknownNotice' : 'console.reconcile.conflictNotice')" :loading="loading" :error="error" :updated-at="latest?.account.updatedAt" @retry="read(true)">
      <ConfigComparison v-if="baseline && latest" v-model:resolved="resolved" :keep-hint="!checkTarget" :baseline="baseline.config" :before="draftConfig()" :after="latest.config" :pending-secret="!!secret" :labels="compareLabels" :format="format" :item="compareItem" caption="" />
      <UNotice v-if="latest && secret" tone="info">{{ t('console.account.secretReconcile') }}</UNotice>
      <UNotice v-else-if="checkTarget" tone="warn">{{ t('console.account.keepTarget') }}</UNotice>
    </ReconcilePanel>
    <UButton v-if="!baseline && !loading" @click="read()">{{ t('console.retry') }}</UButton>
    <!-- 独立表单隔离上游凭据与页面筛选；提交仍由原有页脚操作执行。 -->
    <form v-if="baseline" v-show="!conflictView" id="upstream-account-edit" name="upstream-account-edit" class="ae" autocomplete="off" novalidate :inert="busy || loading || conflictView" @submit.prevent>
      <UFormSection :title="t('console.key.basic')">
        <UFormGrid>
          <UField :label="t('console.guard.ruleFields.name')"><UInput v-model="name" name="upstream-account-name" :aria-label="t('console.guard.ruleFields.name')" /></UField>
          <UField :label="t('console.account.notes')" :hint="t('console.account.notesHint')"><UInput v-model="notes" :placeholder="t('common.v537352400c')" :aria-label="t('console.account.notes')" /></UField>
          <template v-if="isApiKey">
            <UField label="Base URL" :hint="t('console.account.v6c4aaf372d')" span><UInput v-model="baseUrl" name="upstream-account-base-url" type="url" aria-label="Base URL" mono /></UField>
            <UField label="API Key" :hint="t('console.account.v360ebacb03')" span><UInput v-model="apiKey" name="upstream-account-api-key" type="password" autocomplete="new-password" :placeholder="t('console.account.v0ac83d997e')" aria-label="API Key" mono /></UField>
          </template>
        </UFormGrid>
        <UNotice v-if="targetPending" tone="warn">
          {{ t('console.account.secretTarget') }}
          <template #actions><UButton size="sm" :disabled="!baseUrl.trim()" @click="confirmedTarget = baseUrl.trim()">{{ t('console.account.confirmTarget') }}</UButton></template>
        </UNotice>
      </UFormSection>

      <UFormSection :title="t('console.account.vb979acb7c7')" :note="t('console.account.v78adbde1fa')">
        <UFormGrid>
          <UField :label="t('common.v99442dfcd4')"><UInput v-model="maxSlots" type="number" :placeholder="t('console.account.vd60669bb26')" :aria-label="t('common.v99442dfcd4')" mono /></UField>
          <UField :label="t('console.account.weight')" :hint="t('console.account.weightHint')"><UInput v-model="weight" type="number" :aria-label="t('console.account.weight')" mono /></UField>
          <UField v-if="isOpenAi" :label="t('console.account.transport')" :hint="isApiKey ? t('console.account.v533547ff00') : t('console.account.v32e6e9e838')">
            <USegmented v-model="transport" :aria-label="t('console.account.transport')" :options="[{ label: 'SSE', value: 'http' }, { label: t('console.account.v39dabf55cc'), value: 'prefer_websocket' }]" />
          </UField>
          <UField :label="t('console.account.proxy')" :hint="t('console.account.proxyHint')"><DirectorySelect v-model="proxyId" kind="proxies" empty-value="" :empty-label="t('console.account.defaultProxy')" :known-label="proxyEndpoint(proxyId)" :label="t('console.account.proxy')" /></UField>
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
          <GroupPicker v-model="groups" v-model:picked="pickedGroups" :active="!!account" :known="knownGroups" />
        </UField>
      </UFormSection>
    </form>
    <template #footer>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <UButton v-if="!conflictView" :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton>
      <template v-if="conflictView">
        <UButton v-if="resolved" variant="primary" :disabled="!latest || loading || !!error" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else><UButton :disabled="!latest || loading || !!error" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton>
        <UButton variant="primary" :disabled="!merged || loading || !!error" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
      </template>
      <UButton v-else variant="primary" :loading="busy" :disabled="loading || !baseline || targetPending" @click="save()">{{ t('console.save') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动；抵消弹窗正文内边距后自己留边 */
.ae { display: grid; gap: var(--space-5); max-height: min(560px, 68vh); overflow: auto; margin: calc(var(--space-4) * -1); padding: var(--space-4); align-content: start; }
.ae__groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-2); }
.ae__group { display: flex; align-items: center; gap: 8px; height: var(--control-h); padding: 0 var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); font-size: var(--text-sm); cursor: pointer; }
.ae__group.is-on { border-color: var(--accent); background: var(--accent-soft); }
.ae__sw { flex: none; width: 14px; height: 14px; border-radius: 4px; background: color-mix(in srgb, var(--g) 45%, var(--surface)); }
</style>

<style scoped>pre { max-height: 220px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-xs); }</style>
