<script setup lang="ts">
import { ArrowUpCircle, CircleCheck, History, LoaderCircle, RotateCcw } from '@lucide/vue'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { UButton, UDialog, UNotice, USegmented } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import { getSystemUpdateDetail, getSystemUpdateStatus, performSystemUpdate, restartSystem, rollbackSystem } from '@/api/modules/settings/system'
import type { SystemUpdateChannel } from '@/api/modules/settings/system'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, t } from '@/i18n'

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
const notes = computed(() => (detail.value?.notes ?? '').split(/\r?\n/).filter(Boolean).map(line => line.replace(/^[-*] /, '')))
const sending = ref(false)
const pendingId = ref<string | null>(null)
const outcomeUnknown = ref(false)
const actionError = ref('')
const confirmation = ref<'update' | 'rollback' | 'restart' | null>(null)
const running = computed(() => status.value?.operation.status === 'running')
const blocked = computed(() => sending.value || running.value || pendingId.value !== null || outcomeUnknown.value)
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
  if (value && pendingId.value === value.operation.operationId && value.operation.status !== 'running') {
    pendingId.value = null
    outcomeUnknown.value = false
    refreshDetail()
  }
})
// 定时器只读取真实任务状态；不推导完成百分比，也不把断线解释成重启成功。
let timer: ReturnType<typeof setTimeout> | undefined
function scheduleStatus() {
  clearTimeout(timer)
  if (!document.hidden && !statusPending.value && props.open && (running.value || pendingId.value || outcomeUnknown.value)) timer = setTimeout(refreshStatus, 2000)
}
watch([() => props.open, statusPending, running, pendingId, outcomeUnknown], scheduleStatus, { immediate: true })
function visible() { clearTimeout(timer); if (!document.hidden && props.open && !statusPending.value && (running.value || pendingId.value || outcomeUnknown.value)) refreshStatus() }
document.addEventListener('visibilitychange', visible)
onBeforeUnmount(() => { clearTimeout(timer); document.removeEventListener('visibilitychange', visible) })
watch(() => props.open, value => { if (value) { confirmation.value = null; forceRefresh.value = false } })
function check() {
  forceRefresh.value = true
  refreshDetail()
  refreshStatus()
}
async function execute() {
  if (!confirmation.value || blocked.value || !detail.value || !status.value) return
  const kind = confirmation.value
  sending.value = true
  actionError.value = ''
  try {
    const result = kind === 'update'
      ? await performSystemUpdate({ targetVersion: detail.value.latestVersion, channel: channelModel.value }, { silent: true })
      : kind === 'rollback' ? await rollbackSystem({ silent: true }) : await restartSystem({ silent: true })
    pendingId.value = result.operationId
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
  if (!status.value || running.value) return
  pendingId.value = null
  outcomeUnknown.value = false
}
</script>
<template>
  <UDialog :open="open" :title="t('console.system.title')" :description="t('console.system.vb891334052')" size="md" @close="!sending && emit('close')">
<template #title-extra><StatusText :tone="status?.operation.status === 'failed' ? 'danger' : blocked || checking ? 'info' : 'ok'"><LoaderCircle v-if="blocked || checking" :size="12" class="su__spin" />{{ t(checking ? 'console.system.checking' : status?.needRestart ? 'console.system.needRestart' : status?.operation.status === 'running' ? 'console.system.running' : detail?.hasUpdate ? 'console.system.available' : detail ? 'console.system.latestStatus' : 'console.unknown') }}</StatusText></template>
    <dl class="su__grid">
      <div><dt>{{ t('console.system.current') }}</dt><dd class="mono">{{ detail?.currentVersion ?? '—' }}</dd></div>
      <div><dt>{{ t('console.system.latest') }}</dt><dd class="mono">{{ detail?.latestVersion ?? '—' }}</dd></div>
      <div><dt>{{ t('console.system.build') }}</dt><dd>{{ detail?.buildTypeLabel ?? '—' }}</dd></div>
      <div><dt>{{ t('console.system.deployment') }}</dt><dd>{{ detail?.deploymentModeLabel ?? '—' }}</dd></div>
    </dl>
    <div v-if="channelSelectable" class="su__ch"><span class="faint">{{ t('console.system.channel') }}</span><USegmented v-model="channelModel" size="sm" :options="channels" :aria-label="t('console.system.channel')" :disabled="blocked || !!confirmation" /></div>
    <UNotice v-if="detailError || statusError || actionError" tone="danger">{{ actionError || statusError || detailError }}</UNotice>
    <UNotice v-if="detail?.warning || detail?.unsupportedReason" tone="warn">{{ detail.unsupportedReason || detail.warning }}</UNotice>
    <UNotice v-if="status?.needRestart" tone="warn">{{ t('console.system.needRestart') }}</UNotice>
    <section class="su__notes"><h4>{{ t('console.system.notes') }}</h4><ul v-if="notes.length"><li v-for="(line, index) in notes" :key="index">{{ line }}</li></ul><p v-else class="faint">{{ t('console.system.noNotes') }}</p><a v-if="releaseUrl" :href="releaseUrl" target="_blank" rel="noopener noreferrer">{{ t('console.system.release') }}</a></section>
    <!-- 空闲且无错误时不占位；有任务或失败记录时才显示操作状态 -->
    <section v-if="status && (status.operation.status !== 'idle' || status.operation.error)" class="su__log">
      <h4>{{ t('console.system.operation') }}</h4>
      <ul class="mono"><li><span class="faint">{{ status.operation.startedAt ? formatDate(status.operation.startedAt) : '—' }}</span>{{ status.operation.message ?? t('console.system.' + status.operation.status) }}</li><li v-if="status.operation.error" class="is-warn">{{ status.operation.error }}</li></ul>
    </section>
    <UNotice v-if="pendingId || outcomeUnknown" tone="warn" class="su__n">{{ t(pendingId ? 'console.system.accepted' : 'console.system.checkUnknown') }}
      <UButton v-if="status && !running" size="sm" @click="acknowledge">{{ t('console.system.acknowledge') }}</UButton>
    </UNotice>
    <UNotice v-if="confirmation" tone="warn" class="su__n">{{ confirmationText }}</UNotice>
    <template #footer>
      <UButton v-if="!confirmation && !updateUnsupported" variant="ghost" :disabled="blocked || !detail?.updateSupported || !status?.previousVersion" @click="confirmation = 'rollback'"><template #icon><History :size="14" /></template>{{ t('console.system.rollback') }}</UButton>
      <span class="su__sp" />
      <template v-if="confirmation"><UButton :disabled="sending" @click="confirmation = null">{{ t('console.cancel') }}</UButton><UButton variant="danger" :loading="sending" @click="execute">{{ t('console.confirm') }}</UButton></template>
      <template v-else>
        <UButton :loading="checking" :disabled="sending" @click="check"><template #icon><CircleCheck :size="14" /></template>{{ t('console.system.check') }}</UButton>
        <UButton v-if="status?.needRestart" variant="primary" :disabled="blocked" @click="confirmation = 'restart'"><template #icon><RotateCcw :size="14" /></template>{{ t('console.system.restart') }}</UButton>
        <UButton v-else-if="!updateUnsupported" variant="primary" :disabled="blocked || !detail?.hasUpdate || !detail.updateSupported || !status" @click="confirmation = 'update'"><template #icon><ArrowUpCircle :size="14" /></template>{{ t('console.system.update') }}</UButton>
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
.su__notes ul { margin: 0; padding-left: 1.1em; display: grid; gap: 4px; font-size: var(--text-sm); max-height: 120px; overflow: auto; }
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
