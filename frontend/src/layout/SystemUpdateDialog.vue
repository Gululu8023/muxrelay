<script setup lang="ts">
import { ArrowUpCircle, CircleCheck, History, LoaderCircle, RotateCcw } from '@lucide/vue'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { UButton, UDialog, UNotice, USegmented } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import { getSystemUpdateDetail, getSystemUpdateStatus, performSystemUpdate, restartSystem, rollbackSystem } from '@/api/modules/settings/system'
import type { SystemUpdateChannel } from '@/api/modules/settings/system'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, i18n, t } from '@/i18n'
import zhMaintenance from '@/i18n/zh-CN/maintenance.json'
import { renderReleaseNotes } from '@/utils/releaseNotes'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ close: [] }>()
const channel = ref<SystemUpdateChannel>()
const forceRefresh = ref(false)
const { data: detail, error: detailError, loading: checking, refresh: refreshDetail } = useRemoteData(signal =>
  props.open ? getSystemUpdateDetail({ channel: channel.value, refresh: forceRefresh.value }, { signal, silent: true }) : Promise.resolve(undefined))
const { data: status, pending: statusPending, error: statusError, refresh: refreshStatus } = useRemoteData(signal =>
  props.open ? getSystemUpdateStatus({ signal, silent: true }) : Promise.resolve(undefined))
const channelModel = computed({
  get: () => channel.value ?? detail.value?.policy.channel ?? 'stable',
  set: (value: SystemUpdateChannel) => { channel.value = value; forceRefresh.value = false },
})
const channels = computed(() => (detail.value?.policy.availableChannels ?? []).map(value => ({ value, label: value.toUpperCase() })))
// 通道只影响在线更新的目标版本：不支持在线更新（如源码构建）或只有一个通道时不提供切换。
const channelSelectable = computed(() => channels.value.length > 1 && !!detail.value?.updateSupported)
// 详情未加载时按可能支持显示禁用按钮；明确不支持时只保留检查更新，原因由警告提示说明。
const updateUnsupported = computed(() => detail.value?.updateSupported === false)
const notes = computed(() => renderReleaseNotes(detail.value?.notes ?? ''))
const candidateChannel = computed(() => detail.value?.latestVersion?.match(/-(alpha|beta|rc|exp)(?:[.\d-]|$)/)?.[1] ?? 'stable')
const buildLabel = computed(() => {
  const value = detail.value?.buildType
  return value && ['release', 'experimental', 'source', 'dev'].includes(value) ? t('releaseUpdate.buildTypes.' + value) : value ?? '—'
})
const deploymentLabel = computed(() => {
  const value = detail.value?.deploymentMode
  return value && ['source', 'binary', 'docker'].includes(value) ? t('releaseUpdate.deploymentModes.' + value) : value ?? '—'
})
// 运行中的旧后端可能只返回原文；复用中文词条精确识别，未知及动态诊断保持原样。
const updateMessageCodes = new Map<string, string>(Object.entries(zhMaintenance.releaseUpdate.messages).map(([code, message]) => [message, code]))
function updateMessage(message: string | null | undefined, code: string | null | undefined) {
  const messageCode = code ?? (message ? updateMessageCodes.get(message) : undefined)
  const key = 'releaseUpdate.messages.' + messageCode
  return messageCode && i18n.global.te(key) ? t(key) : message
}
const warningMessage = computed(() => detail.value?.unsupportedReason
  ? updateMessage(detail.value.unsupportedReason, detail.value.unsupportedReasonCode)
  : updateMessage(detail.value?.warning, detail.value?.warningCode))
const operationMessage = computed(() => updateMessage(status.value?.operation.message, status.value?.operation.messageCode)
  ?? t('console.system.' + (status.value?.operation.status ?? 'idle')))
const operationErrorMessage = computed(() => updateMessage(status.value?.operation.error, status.value?.operation.errorCode))
const sending = ref(false)
const pendingId = ref<string | null>(null)
const activeOperationId = ref<string | null>(null)
const outcomeUnknown = ref(false)
const waiting = ref(false)
let pollDeadline = 0
const actionError = ref('')
const confirmation = ref<'update' | 'rollback' | 'restart' | null>(null)
const running = computed(() => status.value?.operation.status === 'running')
const blocked = computed(() => sending.value || running.value || pendingId.value !== null || outcomeUnknown.value)
const showOperation = computed(() => running.value || activeOperationId.value !== null && activeOperationId.value === status.value?.operation.operationId)
const confirmationText = computed(() => confirmation.value === 'restart'
  ? t('console.system.confirmRestart')
  : t(confirmation.value === 'update' ? 'console.system.confirmUpdate' : 'console.system.confirmRollback', {
      version: confirmation.value === 'update' ? detail.value?.latestVersion ?? '—' : status.value?.previousVersion ?? '—',
    }))
const releaseUrl = computed(() => {
  const value = detail.value?.releaseUrl
  return value && /^https?:\/\//.test(value) ? value : undefined
})
watch(status, value => {
  // 只接续正在执行或本轮发起的操作，不把后端保留的历史终态恢复到弹窗。
  if (value?.operation.status === 'running') activeOperationId.value = value.operation.operationId
  if (value && pendingId.value === value.operation.operationId && value.operation.status !== 'running') {
    pendingId.value = null
    outcomeUnknown.value = false
    refreshDetail()
  } else if (value && value.operation.status === 'running' && (!pendingId.value || pendingId.value === value.operation.operationId)) {
    pollDeadline = Date.now() + 60_000
    if (pendingId.value === value.operation.operationId) outcomeUnknown.value = false
  }
})
// 定时器只读取真实任务状态；不推导完成百分比，也不把断线解释成重启成功。
let timer: ReturnType<typeof setTimeout> | undefined
function scheduleStatus() {
  clearTimeout(timer)
  if (waiting.value && !document.hidden && !statusPending.value && props.open && (running.value || pendingId.value || outcomeUnknown.value)) {
    if (!pollDeadline) pollDeadline = Date.now() + 60_000
    if (Date.now() >= pollDeadline) { outcomeUnknown.value = true; return }
    timer = setTimeout(refreshStatus, 2000)
  }
}
watch([() => props.open, statusPending, running, pendingId, outcomeUnknown, waiting], scheduleStatus, { immediate: true })
function visible() { clearTimeout(timer); if (waiting.value && !document.hidden && props.open && !statusPending.value && (running.value || pendingId.value || outcomeUnknown.value)) refreshStatus() }
document.addEventListener('visibilitychange', visible)
onBeforeUnmount(() => { clearTimeout(timer); document.removeEventListener('visibilitychange', visible) })
// 关窗时先读取当前快照，再让 useRemoteData 清空数据；未完成或结果未知的操作仍需接续。
watch(() => props.open, value => {
  waiting.value = value
  if (value) { confirmation.value = null; forceRefresh.value = false; pollDeadline = Date.now() + 60_000 }
  else if (!blocked.value) { activeOperationId.value = null; actionError.value = '' }
}, { immediate: true, flush: 'sync' })
function check() {
  waiting.value = true
  pollDeadline = Date.now() + 60_000
  forceRefresh.value = true
  refreshDetail()
  refreshStatus()
}
async function execute() {
  if (!confirmation.value || blocked.value || !detail.value || !status.value || statusPending.value || statusError.value) return
  if (confirmation.value === 'update' && (checking.value || detailError.value || detail.value.policy.channel !== channelModel.value)) return
  const kind = confirmation.value
  waiting.value = true
  pollDeadline = Date.now() + 60_000
  sending.value = true
  actionError.value = ''
  activeOperationId.value = null
  try {
    const result = kind === 'update'
      ? await performSystemUpdate({ targetVersion: detail.value.latestVersion, channel: channelModel.value }, { silent: true })
      : kind === 'rollback' ? await rollbackSystem({ silent: true }) : await restartSystem({ silent: true })
    pendingId.value = result.operationId
    activeOperationId.value = result.operationId
    confirmation.value = null
    refreshStatus()
  }
  catch (cause) {
    actionError.value = operationError(cause)
    // 写请求未收到确认时不自动重放，先查询真实状态再由用户核对。
    outcomeUnknown.value = true
    confirmation.value = null
    refreshStatus()
  }
  finally { sending.value = false }
}
function acknowledge() {
  // 只停止客户端等待；保留服务端快照，后台 running 仍阻止重复操作。
  waiting.value = false
  clearTimeout(timer)
  pendingId.value = null
  outcomeUnknown.value = false
}
</script>
<template>
  <UDialog :open="open" :title="t('console.system.title')" :description="t('console.system.vb891334052')" size="md" @close="!sending && emit('close')">
<template #title-extra><StatusText :tone="outcomeUnknown ? 'warn' : showOperation && status?.operation.status === 'failed' ? 'danger' : blocked || checking ? 'info' : 'ok'"><LoaderCircle v-if="checking || sending || waiting && !outcomeUnknown && (running || !!pendingId)" :size="12" class="su__spin" />{{ outcomeUnknown ? t('releaseUpdate.unknownShort') : t(checking ? 'console.system.checking' : status?.needRestart ? 'console.system.needRestart' : status?.operation.status === 'running' ? 'console.system.running' : detail?.hasUpdate ? 'console.system.available' : detail ? 'console.system.latestStatus' : 'console.unknown') }}</StatusText></template>
    <dl class="su__grid">
      <div><dt>{{ t('console.system.current') }}</dt><dd class="mono">{{ detail?.currentVersion ?? '—' }}</dd></div>
      <div><dt>{{ t('console.system.latest') }}</dt><dd class="mono">{{ detail?.latestVersion ?? '—' }} <span v-if="detail?.latestVersion" class="faint">{{ t('releaseUpdate.types.' + candidateChannel) }}</span></dd></div>
      <div><dt>{{ t('console.system.build') }}</dt><dd>{{ buildLabel }}</dd></div>
      <div><dt>{{ t('console.system.deployment') }}</dt><dd>{{ deploymentLabel }}</dd></div>
    </dl>
    <div v-if="channelSelectable" class="su__ch"><span class="faint">{{ t('console.system.channel') }}</span><USegmented v-model="channelModel" size="sm" :options="channels" :aria-label="t('console.system.channel')" :disabled="blocked || !!confirmation" /></div>
    <p v-if="channelSelectable" class="faint">{{ t('releaseUpdate.channels.' + channelModel) }}</p>
    <UNotice v-if="detailError || statusError || actionError" tone="danger">{{ actionError || statusError || detailError }}</UNotice>
    <UNotice v-if="detail?.warning || detail?.unsupportedReason" tone="warn">{{ warningMessage }}</UNotice>
    <UNotice v-if="status?.needRestart" tone="warn">{{ t('console.system.needRestart') }}</UNotice>
    <section v-if="detail?.hasUpdate" class="su__notes"><h4>{{ t('console.system.notes') }}</h4><div v-if="notes" class="su__markdown" v-html="notes" /><p v-else class="faint">{{ t('console.system.noNotes') }}</p><a v-if="releaseUrl" :href="releaseUrl" target="_blank" rel="noopener noreferrer">{{ t('console.system.release') }}</a></section>
    <!-- 本轮操作终态保留至关窗，运行中的操作始终展示真实状态 -->
    <section v-if="status && showOperation" class="su__log">
      <h4>{{ t('console.system.operation') }}</h4>
      <ul class="mono"><li><span class="faint">{{ status.operation.startedAt ? formatDate(status.operation.startedAt) : '—' }}</span>{{ operationMessage }}</li><li v-if="status.operation.error" class="is-warn">{{ operationErrorMessage }}</li></ul>
    </section>
    <UNotice v-if="pendingId || outcomeUnknown" tone="warn" class="su__n">{{ t(outcomeUnknown ? 'releaseUpdate.unknown' : 'console.system.accepted') }}
      <UButton size="sm" @click="check">{{ t('releaseUpdate.recheck') }}</UButton>
      <UButton v-if="waiting" size="sm" @click="acknowledge">{{ t('releaseUpdate.stopWaiting') }}</UButton>
    </UNotice>
    <UNotice v-if="confirmation" tone="warn" class="su__n">{{ confirmationText }}</UNotice>
    <template #footer>
      <UButton v-if="!confirmation && !updateUnsupported" variant="ghost" :disabled="blocked || !detail?.updateSupported || !status?.previousVersion" @click="confirmation = 'rollback'"><template #icon><History :size="14" /></template>{{ t('console.system.rollback') }}</UButton>
      <span class="su__sp" />
      <template v-if="confirmation"><UButton :disabled="sending" @click="confirmation = null">{{ t('console.cancel') }}</UButton><UButton variant="danger" :loading="sending" @click="execute">{{ t('console.confirm') }}</UButton></template>
      <template v-else>
        <UButton :loading="checking" :disabled="sending" @click="check"><template #icon><CircleCheck :size="14" /></template>{{ t('console.system.check') }}</UButton>
        <UButton v-if="status?.needRestart" variant="primary" :disabled="blocked" @click="confirmation = 'restart'"><template #icon><RotateCcw :size="14" /></template>{{ t('console.system.restart') }}</UButton>
        <UButton v-else-if="!updateUnsupported" variant="primary" :disabled="blocked || checking || !!detailError || !detail?.hasUpdate || !detail.updateSupported || detail.policy.channel !== channelModel || !status" @click="confirmation = 'update'"><template #icon><ArrowUpCircle :size="14" /></template>{{ t('console.system.update') }}</UButton>
      </template>
    </template>
  </UDialog>
</template>
<style scoped>
.su__grid { margin: 0 0 var(--space-4); display: grid; grid-template-columns: repeat(4, 1fr); gap: var(--space-3); }
.su__grid div { display: grid; gap: 2px; }
.su__grid dt { font-size: var(--text-xs); color: var(--text-3); }
.su__grid dd { margin: 0; font-weight: 600; }
.su__notes, .su__log { margin-top: var(--space-4); }
h4 { margin: 0 0 var(--space-2); font-size: var(--fs-section); font-weight: var(--fw-title); color: var(--text-2); }
.su__markdown { max-height: 300px; overflow: auto; font-size: var(--text-sm); line-height: 1.6; overflow-wrap: anywhere; }
.su__markdown :deep(p), .su__markdown :deep(ul), .su__markdown :deep(ol) { margin: 0 0 var(--space-2); }
.su__markdown :deep(ul), .su__markdown :deep(ol) { padding-left: 1.5em; }
.su__markdown :deep(h1), .su__markdown :deep(h2), .su__markdown :deep(h3), .su__markdown :deep(h4) { margin: var(--space-3) 0 var(--space-2); font-size: var(--fs-section); }
.su__markdown :deep(pre) { padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); overflow-x: auto; white-space: pre; }
.su__markdown :deep(code) { font-size: 0.95em; }
.su__log ul { margin: 0; padding: var(--space-3); list-style: none; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); display: grid; gap: 4px; max-height: 160px; overflow: auto; }
.su__log li { display: flex; gap: 10px; }
.su__log li.is-warn { color: var(--warn); }
.su__n { margin-top: var(--space-4); }
.su__ch { display: flex; align-items: center; gap: var(--space-3); margin-bottom: var(--space-4); font-size: var(--text-sm); }
.su__notes p { margin: 0; font-size: var(--text-sm); }
.su__sp { flex: 1; }
.su__spin { animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }

.su__notes pre { white-space: pre-wrap; overflow-wrap: anywhere; font: inherit; max-height: 240px; overflow: auto; }
</style>
