<script setup lang="ts">
import { ArrowUpCircle, Check, Circle, CircleAlert, CircleCheck, History, LoaderCircle, RefreshCw, RotateCcw, TriangleAlert } from '@lucide/vue'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { UButton, UDialog, USegmented } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import { getSystemUpdateDetail, getSystemUpdateStatus, performSystemUpdate, restartSystem, rollbackSystem } from '@/api/modules/settings/system'
import type { SystemUpdateChannel, SystemUpdateStatus } from '@/api/modules/settings/system'
import { ApiError } from '@/api/request'
import { useConfirm } from '@/composables/useConfirm'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { i18n, t } from '@/i18n'
import zhMaintenance from '@/i18n/zh-CN/maintenance.json'
import { renderReleaseNotes } from '@/utils/releaseNotes'

/**
 * 系统更新窗口。
 *  - 只确认一次：「更新并重启」与回滚在安装成功后自动重启，重启由新实例确认后提示刷新页面
 *  - 版本信息与通道固定在顶部，下方状态区固定高度、同一时间只显示一种状态，窗口高度不随流程变化
 *  - 刷新页面只在服务确认恢复且当前版本等于目标版本后出现，点击即整页刷新加载新版本前端，不回到检查更新
 */
const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ close: [] }>()
const { confirm } = useConfirm()
const channel = ref<SystemUpdateChannel>()
const forceRefresh = ref(false)
// 同一次开窗内切换通道保留上次成功的版本与说明，关窗才清空。旧详情不能作为更新目标。
const { data: detail, error: detailError, pending: checking, refresh: refreshDetail } = useRemoteData(signal =>
  getSystemUpdateDetail({ channel: channel.value, refresh: forceRefresh.value }, { signal, silent: true }),
  { key: () => props.open, enabled: () => props.open })
const { data: status, pending: statusPending, error: statusError, refresh: refreshStatus } = useRemoteData(signal =>
  props.open ? getSystemUpdateStatus({ signal, silent: true }) : Promise.resolve(undefined))
// 选中项与说明跟随已展示的详情，channel 保留请求目标，失败后再次点选同一目标也要重新读取。
const channelModel = computed({
  get: () => detail.value?.policy.channel ?? 'stable',
  set: (value: SystemUpdateChannel) => {
    if (value === channel.value) { if (!checking.value) refreshDetail(); return }
    channel.value = value; forceRefresh.value = false
  },
})
// 通道说明放在各选项的悬停提示里，通道行保持一行。
const channels = computed(() => (detail.value?.policy.availableChannels ?? []).map(value => ({ value, label: value.toUpperCase(), title: t('releaseUpdate.channels.' + value) })))
// 通道只影响在线更新的目标版本：不支持在线更新（如源码构建）或只有一个通道时不提供切换。
const channelSelectable = computed(() => channels.value.length > 1 && !!detail.value?.updateSupported)
const updateUnsupported = computed(() => detail.value?.updateSupported === false)
const notes = computed(() => renderReleaseNotes(detail.value?.notes ?? ''))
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
const statusErrorMessage = computed(() => updateMessage(statusError.value, undefined))
const rollbackBlockedReason = computed(() => updateMessage(status.value?.rollbackBlockedReason, undefined))
const releaseUrl = computed(() => {
  const value = detail.value?.releaseUrl
  return value && /^https?:\/\//.test(value) ? value : undefined
})

type Kind = 'update' | 'rollback' | 'restart'
type Command = { kind: 'update', target: string, channel: SystemUpdateChannel } | { kind: 'rollback' | 'restart', target: string }
/**
 * 本轮流程。安装（更新或回滚）成功后自动重启，重启由新实例确认后才算完成。
 * auto 为假时安装完成即停在「等待重启」：关窗后再开不能意外重启，打开时接续的历史操作也不自动重启。
 */
const flow = ref<{ kind: Kind, target: string | null, stage: 'install' | 'restart' | 'done', failed: boolean, mismatched: boolean, auto: boolean } | null>(null)
const sending = ref(false)
const pendingId = ref<string | null>(null)
const activeOperationId = ref<string | null>(null)
const outcomeUnknown = ref(false)
const waiting = ref(false)
let pollDeadline = 0
const actionError = ref('')
const checkedAt = ref('')
const log = ref<{ time: string, text: string, warn?: boolean }[]>([])
const clock = () => new Date().toLocaleTimeString(i18n.global.locale.value, { hour12: false })
const running = computed(() => status.value?.operation.status === 'running')
const blocked = computed(() => sending.value || running.value || pendingId.value !== null || outcomeUnknown.value)
const detailReady = computed(() => !!detail.value && !checking.value && !detailError.value && (channel.value === undefined || detail.value.policy.channel === channel.value))
watch(detail, value => { if (value) checkedAt.value = clock() })
// 只有在线更新依赖目标通道。回滚和重启依据本机部署能力与最新操作状态判断。
function canAct(kind: Kind) {
  if (!props.open || blocked.value || checking.value || !detail.value || !status.value || statusPending.value || statusError.value) return false
  if (kind === 'restart') return status.value.needRestart && !!status.value.currentVersion
  if (kind === 'rollback') return detail.value.updateSupported && !!status.value.previousVersion && !status.value.rollbackBlockedReason
  return detailReady.value && detail.value.updateSupported && detail.value.hasUpdate && !!detail.value.latestVersion && !status.value.needRestart
}

function pushLog(text: string | null | undefined, warn = false) {
  if (text && log.value.at(-1)?.text !== text) log.value.push({ time: clock(), text, warn })
}
// 操作记录只展示服务端的真实进度消息，不推导百分比，也不把断线解释成重启成功。
watch([() => status.value?.operation.operationId, operationMessage, operationErrorMessage], () => {
  if (!flow.value || !activeOperationId.value || status.value?.operation.operationId !== activeOperationId.value) return
  pushLog(operationMessage.value)
  if (status.value?.operation.error) pushLog(operationErrorMessage.value, true)
})

function settle(value: SystemUpdateStatus) {
  const current = flow.value
  if (!current) return
  if (value.operation.status === 'failed') { current.failed = true; return }
  // ID 相同仍须核对实际安装目标；确认的版本不能被后台状态替换，更不能据此重启其他版本。
  if (!current.target || value.operation.targetVersion !== current.target || value.currentVersion !== current.target) {
    current.mismatched = true
    current.auto = false
    return
  }
  if (current.stage === 'install') {
    if (!value.needRestart) { current.stage = 'done'; return }
    // 用户在确认时已同意安装后重启；未开窗等待时不自动重启，交由「等待重启」状态手动处理。
    if (!current.auto || !props.open || !waiting.value) { flow.value = null; return }
    current.stage = 'restart'
    void send({ kind: 'restart', target: current.target })
    return
  }
  if (current.stage === 'restart') {
    if (value.needRestart) current.mismatched = true
    else current.stage = 'done'
  }
}
watch(status, value => {
  if (!value) return
  const operation = value.operation, operationId = operation.operationId
  // 被动接续的任务可能已被其他窗口的新操作替换；旧 ID 消失不代表成功，停止旧流程并保留待确认与超时处理。
  if (!pendingId.value && flow.value && !flow.value.auto && activeOperationId.value && operationId !== activeOperationId.value) {
    activeOperationId.value = null
    flow.value = null
    outcomeUnknown.value = true
    return
  }
  // 只接续正在执行或本轮发起的操作，不把后端保留的历史终态恢复到窗口。
  if (operation.status === 'running' && operationId) {
    // 打开时发现正在执行的操作，按其类型展示进度；该操作完成后不自动重启。
    if (!flow.value && !sending.value && !pendingId.value && !outcomeUnknown.value && operation.kind) {
      activeOperationId.value = operationId
      flow.value = { kind: operation.kind, target: operation.targetVersion, stage: operation.kind === 'restart' ? 'restart' : 'install', failed: false, mismatched: false, auto: false }
    }
    if (operationId === pendingId.value || operationId === activeOperationId.value) {
      pollDeadline = Date.now() + 60_000
      outcomeUnknown.value = false
    }
  }
  // 空 ID（包括 idle 的 null）与未知 POST 结果没有归属关系；只有匹配 ID 的明确终态可结算。
  const expectedId = pendingId.value ?? activeOperationId.value
  if (!operationId || !expectedId || operationId !== expectedId || !['succeeded', 'failed'].includes(operation.status)) return
  pendingId.value = null
  activeOperationId.value = null
  outcomeUnknown.value = false
  settle(value)
  refreshDetail()
})
// 定时器只读取真实任务状态。重启期间服务暂不可达属正常，超过等待时间才转为结果待确认。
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
// 关窗时先读取当前快照，再让 useRemoteData 清空数据；未完成或结果未知的操作仍需接续，但不再自动重启。
watch(() => props.open, value => {
  waiting.value = value
  if (value) { forceRefresh.value = false; pollDeadline = Date.now() + 60_000 }
  else if (!blocked.value) { activeOperationId.value = null; actionError.value = ''; flow.value = null; log.value = [] }
  else if (flow.value) flow.value.auto = false
}, { immediate: true, flush: 'sync' })
function check() {
  waiting.value = true
  pollDeadline = Date.now() + 60_000
  // 切换失败后仍选中上次成功的通道。手动检查以可见选项为准，重试其他通道需再次点选。
  if (detail.value && detailError.value) channel.value = detail.value.policy.channel
  forceRefresh.value = true
  refreshDetail()
  refreshStatus()
}
// 收到明确拒绝（4xx，超时除外）说明服务端未执行，可按真实状态继续；其余情况结果未知，不自动重放。
const rejected = (cause: unknown) => cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408
async function send(command: Command) {
  waiting.value = true
  pollDeadline = Date.now() + 60_000
  sending.value = true
  actionError.value = ''
  activeOperationId.value = null
  try {
    const target = { targetVersion: command.target }
    const result = command.kind === 'update'
      ? await performSystemUpdate({ ...target, channel: command.channel }, { silent: true })
      : command.kind === 'rollback' ? await rollbackSystem(target, { silent: true }) : await restartSystem(target, { silent: true })
    if (result.operationId) {
      pendingId.value = result.operationId
      activeOperationId.value = result.operationId
    } else {
      outcomeUnknown.value = true
      if (flow.value) flow.value.auto = false
    }
    refreshStatus()
  }
  catch (cause) {
    const message = operationError(cause)
    actionError.value = updateMessage(message, undefined) ?? message
    // 被拒绝时回到真实状态：例如未启用在线重启时停在「等待重启」，并显示服务端原因。
    if (rejected(cause)) flow.value = null
    else {
      outcomeUnknown.value = true
      if (flow.value) flow.value.auto = false
    }
    refreshStatus()
  }
  finally { sending.value = false }
}
const versionOf = (kind: Kind) => kind === 'update' ? detail.value?.latestVersion ?? null : kind === 'rollback' ? status.value?.previousVersion ?? null : status.value?.currentVersion ?? null
async function start(kind: Kind) {
  if (!canAct(kind)) return
  const version = versionOf(kind)
  if (!version) return
  const command: Command = kind === 'update' ? { kind, target: version, channel: detail.value!.policy.channel } : { kind, target: version }
  const ok = await confirm({
    title: t(kind === 'update' ? 'console.system.update' : kind === 'rollback' ? 'console.system.rollback' : 'console.system.restart'),
    message: t(kind === 'update' ? 'console.system.confirmUpdate' : kind === 'rollback' ? 'console.system.confirmRollback' : 'console.system.confirmRestart', { version: version ?? '—' }),
    danger: kind === 'rollback',
  })
  // 确认期间状态可能变化，作答后重新检查前置条件。
  if (!ok || !canAct(kind)) return
  // 确认框中的版本与通道构成同一命令，确认期间变化时必须重新确认，不能读取新详情替换目标。
  if (versionOf(kind) !== version || command.kind === 'update' && detail.value!.policy.channel !== command.channel) {
    actionError.value = t('console.system.targetChanged')
    return
  }
  log.value = []
  flow.value = { kind, target: version, stage: kind === 'restart' ? 'restart' : 'install', failed: false, mismatched: false, auto: true }
  await send(command)
}
function acknowledge() {
  // 只停止客户端等待；保留服务端快照，后台 running 仍阻止重复操作。
  waiting.value = false
  clearTimeout(timer)
  pendingId.value = null
  activeOperationId.value = null
  outcomeUnknown.value = false
  flow.value = null
}
function reloadPage() { window.location.reload() }

type View = 'checking' | 'checkError' | 'unsupported' | 'pendingRestart' | 'available' | 'latest' | 'progress'
const view = computed<View>(() => {
  if (flow.value || outcomeUnknown.value || pendingId.value || running.value) return 'progress'
  if (checking.value) return 'checking'
  if (detailError.value || !detail.value) return 'checkError'
  if (status.value?.needRestart) return 'pendingRestart'
  if (updateUnsupported.value) return 'unsupported'
  return detail.value.hasUpdate ? 'available' : 'latest'
})
// 完成需由新实例确认：不再需要重启且当前版本等于目标版本，才提示刷新页面。
const finished = computed(() => flow.value?.stage === 'done' && !flow.value.failed && !outcomeUnknown.value)
const reloadReady = computed(() => finished.value && !statusPending.value && !statusError.value && !!flow.value?.target && status.value?.currentVersion === flow.value.target && !status.value.needRestart)
const mismatch = computed(() => !!flow.value?.mismatched || finished.value && !reloadReady.value)
type StepState = 'done' | 'running' | 'todo' | 'failed'
const steps = computed(() => {
  const value = flow.value
  if (!value) return []
  const target = value.target ?? '—'
  // 失败标在发生失败的那一步；重启期间服务暂不可达时，重启视为已发出，进入等待恢复。
  const down = value.stage === 'restart' && !value.failed && !value.mismatched && !!pendingId.value && !!statusError.value
  const install: StepState = value.kind === 'restart' || value.stage !== 'install' ? 'done' : value.failed || value.mismatched ? 'failed' : 'running'
  const restart: StepState = value.stage === 'install' ? 'todo' : value.stage === 'done' || down ? 'done' : value.failed || value.mismatched ? 'failed' : 'running'
  const recover: StepState = reloadReady.value ? 'done' : down ? 'running' : 'todo'
  return [
    { label: t(value.kind === 'update' ? 'console.system.stepInstall' : value.kind === 'rollback' ? 'console.system.stepRollback' : 'console.system.stepInstalled', { version: target }), state: install },
    { label: t('console.system.stepRestart'), state: restart },
    { label: t('console.system.stepRecover'), state: recover },
  ]
})
const chip = computed<{ tone: 'ok' | 'warn' | 'danger' | 'info', text: string, spin?: boolean }>(() => {
  if (view.value === 'progress') {
    if (outcomeUnknown.value) return { tone: 'warn', text: t('releaseUpdate.unknownShort') }
    if (flow.value?.failed) return { tone: 'danger', text: t('console.system.failed') }
    if (mismatch.value) return { tone: 'warn', text: t('console.system.needCheck') }
    if (reloadReady.value) return { tone: 'ok', text: t('console.system.succeeded') }
    return { tone: 'info', text: t('console.system.running'), spin: true }
  }
  return ({
    checking: { tone: 'info', text: t('console.system.checking'), spin: true },
    checkError: { tone: 'warn', text: t('console.system.checkFailedShort') },
    unsupported: { tone: 'warn', text: t('console.system.unsupportedShort') },
    pendingRestart: { tone: 'warn', text: t('console.system.needRestart') },
    available: { tone: 'ok', text: t('console.system.available') },
    latest: { tone: 'ok', text: t('console.system.latestStatus') },
  } as const)[view.value]
})
const showRollback = computed(() => ['latest', 'available', 'pendingRestart'].includes(view.value) && !!detail.value?.updateSupported && (!!status.value?.previousVersion || !!rollbackBlockedReason.value))
</script>
<template>
  <UDialog :open="open" :title="t('console.system.title')" :description="t('console.system.vb891334052')" size="md" @close="!sending && emit('close')">
    <template #title-extra><StatusText :tone="chip.tone"><LoaderCircle v-if="chip.spin" :size="12" class="su__spin" />{{ chip.text }}</StatusText></template>
    <!-- 固定区：版本信息与通道，任何状态下都在；版本号后缀已说明版本类型，过长时截断并可悬停查看 -->
    <dl class="su__grid">
      <div><dt>{{ t('console.system.current') }}</dt><dd class="mono su__ver" :title="detail?.currentVersion">{{ detail?.currentVersion ?? '—' }}</dd></div>
      <div><dt>{{ t('console.system.latest') }}</dt><dd class="mono su__ver" :title="detail?.latestVersion">{{ detail?.latestVersion ?? '—' }}</dd></div>
      <div><dt>{{ t('console.system.build') }}</dt><dd>{{ buildLabel }}</dd></div>
      <div><dt>{{ t('console.system.deployment') }}</dt><dd>{{ deploymentLabel }}</dd></div>
    </dl>
    <div v-if="channelSelectable" class="su__ch"><span class="faint">{{ t('console.system.channel') }}</span><USegmented v-model="channelModel" size="sm" :options="channels" :aria-label="t('console.system.channel')" :disabled="blocked || !!flow" /></div>

    <!-- 状态区：固定高度，同一时间只显示一种状态，内容超出时在区内滚动 -->
    <section class="su__panel" :class="{ 'is-flush': view === 'available' }">
      <p v-if="actionError || statusError && view !== 'progress'" class="su__line is-danger">{{ actionError || statusErrorMessage }}</p>
      <p v-if="showRollback && rollbackBlockedReason" class="su__line is-warn">{{ rollbackBlockedReason }}</p>

      <div v-if="view === 'checking'" class="su__empty"><LoaderCircle :size="28" class="su__spin faint" /><b>{{ t('console.system.checking') }}</b></div>

      <div v-else-if="view === 'checkError'" class="su__empty">
        <CircleAlert :size="32" class="is-warn" /><b>{{ t('console.system.checkFailed') }}</b><span class="faint">{{ detailError || statusErrorMessage }}</span>
      </div>

      <div v-else-if="view === 'unsupported'" class="su__empty">
        <TriangleAlert :size="32" class="is-warn" /><b>{{ t('console.system.unsupported') }}</b><span v-if="warningMessage" class="faint">{{ warningMessage }}</span>
      </div>

      <div v-else-if="view === 'pendingRestart'" class="su__empty">
        <RotateCcw :size="32" class="is-warn" /><b>{{ t('console.system.installedTitle', { version: status?.currentVersion ?? '—' }) }}</b><span class="faint">{{ t('console.system.installedHint') }}</span>
      </div>

      <div v-else-if="view === 'latest'" class="su__empty">
        <CircleCheck :size="32" class="is-ok" /><b>{{ t('console.system.latestStatus') }}</b><span v-if="checkedAt" class="faint">{{ t('console.system.checkedAt', { time: checkedAt }) }}</span>
        <span v-if="warningMessage" class="faint is-warn">{{ warningMessage }}</span>
      </div>

      <template v-else-if="view === 'available'">
        <div class="su__notes-head"><b>{{ t('console.system.notesTitle', { version: detail?.latestVersion ?? '—' }) }}</b><a v-if="releaseUrl" :href="releaseUrl" target="_blank" rel="noopener noreferrer">{{ t('console.system.release') }}</a></div>
        <p v-if="warningMessage" class="su__line is-warn">{{ warningMessage }}</p>
        <div :inert="!detailReady">
          <div v-if="notes" class="su__markdown" v-html="notes" />
          <p v-else class="faint su__line">{{ t('console.system.noNotes') }}</p>
        </div>
      </template>

      <div v-else class="su__progress">
        <ol v-if="steps.length" class="su__steps">
          <li v-for="(step, i) in steps" :key="i" :class="'is-' + step.state">
            <Check v-if="step.state === 'done'" :size="14" />
            <LoaderCircle v-else-if="step.state === 'running'" :size="14" class="su__spin" />
            <CircleAlert v-else-if="step.state === 'failed'" :size="14" />
            <Circle v-else :size="14" />
            <span>{{ step.label }}</span>
          </li>
        </ol>
        <div v-if="outcomeUnknown" class="su__result is-warn">
          <TriangleAlert :size="16" /><span>{{ t('releaseUpdate.unknown') }}</span>
          <span class="su__inline">
            <UButton size="sm" @click="check"><template #icon><RefreshCw :size="13" /></template>{{ t('releaseUpdate.recheck') }}</UButton>
            <UButton v-if="waiting" size="sm" variant="ghost" @click="acknowledge">{{ t('releaseUpdate.stopWaiting') }}</UButton>
          </span>
        </div>
        <p v-else-if="flow?.failed" class="su__result is-danger"><CircleAlert :size="16" />{{ t(flow.stage === 'restart' ? 'console.system.failedRestart' : flow.kind === 'rollback' ? 'console.system.failedRollback' : 'console.system.failedUpdate') }}</p>
        <p v-else-if="mismatch" class="su__result is-warn"><TriangleAlert :size="16" />{{ t('console.system.mismatch', { current: status?.currentVersion ?? '—', target: flow?.target ?? '—' }) }}</p>
        <p v-else-if="reloadReady" class="su__result is-ok"><CircleCheck :size="16" />{{ t(flow?.kind === 'rollback' ? 'console.system.doneRollback' : flow?.kind === 'restart' ? 'console.system.doneRestart' : 'console.system.doneUpdate', { version: status?.currentVersion ?? '—' }) }}</p>
        <ul v-if="log.length" class="su__log mono"><li v-for="(line, i) in log" :key="i" :class="{ 'is-warn': line.warn }"><span class="faint">{{ line.time }}</span>{{ line.text }}</li></ul>
      </div>
    </section>

    <template #footer>
      <UButton v-if="showRollback" variant="ghost" :disabled="!canAct('rollback')" :title="rollbackBlockedReason ?? undefined" @click="start('rollback')"><template #icon><History :size="14" /></template>{{ t('console.system.rollback') }}</UButton>
      <span class="su__sp" />
      <template v-if="view === 'available'">
        <UButton :loading="checking" :disabled="sending" @click="check"><template #icon><CircleCheck :size="14" /></template>{{ t('releaseUpdate.recheck') }}</UButton>
        <UButton variant="primary" :disabled="!canAct('update')" @click="start('update')"><template #icon><ArrowUpCircle :size="14" /></template>{{ t('console.system.update') }}</UButton>
      </template>
      <template v-else-if="view === 'pendingRestart'">
        <UButton :loading="checking" :disabled="sending" @click="check"><template #icon><CircleCheck :size="14" /></template>{{ t('releaseUpdate.recheck') }}</UButton>
        <UButton variant="primary" :disabled="!canAct('restart')" @click="start('restart')"><template #icon><RotateCcw :size="14" /></template>{{ t('console.system.restart') }}</UButton>
      </template>
      <template v-else-if="view === 'latest' || view === 'unsupported'">
        <UButton :disabled="sending" @click="check"><template #icon><CircleCheck :size="14" /></template>{{ t('releaseUpdate.recheck') }}</UButton>
        <UButton variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton>
      </template>
      <template v-else-if="view === 'checkError'">
        <UButton @click="emit('close')">{{ t('console.close') }}</UButton>
        <UButton variant="primary" @click="check"><template #icon><RefreshCw :size="14" /></template>{{ t('releaseUpdate.recheck') }}</UButton>
      </template>
      <template v-else-if="view === 'checking'">
        <UButton loading disabled>{{ t('console.system.checking') }}</UButton>
        <UButton @click="emit('close')">{{ t('console.close') }}</UButton>
      </template>
      <UButton v-else-if="reloadReady" variant="primary" @click="reloadPage"><template #icon><RefreshCw :size="14" /></template>{{ t('console.system.reload') }}</UButton>
      <template v-else-if="flow?.failed || mismatch">
        <UButton @click="emit('close')">{{ t('console.close') }}</UButton>
        <!-- 失败后重试仍需确认，目标版本可能已随重新检查变化 -->
        <UButton v-if="flow?.failed && flow.stage === 'install' && flow.kind !== 'restart'" variant="primary" :disabled="!canAct(flow.kind)" @click="start(flow.kind)"><template #icon><RefreshCw :size="14" /></template>{{ t('console.retry') }}</UButton>
        <UButton v-else variant="primary" :disabled="checking" @click="flow = null; check()"><template #icon><RefreshCw :size="14" /></template>{{ t('releaseUpdate.recheck') }}</UButton>
      </template>
      <UButton v-else :disabled="sending" @click="emit('close')">{{ t('console.close') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
.su__grid { margin: 0 0 var(--space-4); display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: var(--space-3); }
.su__grid div { display: grid; gap: 2px; min-width: 0; }
.su__grid dt { font-size: var(--text-xs); color: var(--text-3); }
.su__grid dd { margin: 0; font-weight: 600; }
.su__ver { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.su__ch { display: flex; align-items: center; gap: var(--space-3); margin-bottom: var(--space-4); font-size: var(--text-sm); }
.su__ch > .faint { flex: none; white-space: nowrap; }
/* 状态区固定高度，窗口整体高度因此不随状态变化 */
.su__panel { height: 320px; overflow: auto; border: 1px solid var(--line); border-radius: var(--radius-md); padding: var(--space-4); }
.su__panel.is-flush { padding-top: 0; }
.su__line { margin: 0 0 var(--space-3); font-size: var(--text-sm); }
.su__empty { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: var(--space-2); text-align: center; font-size: var(--text-sm); }
.su__empty b { font-size: var(--text-md); }
.is-ok { color: var(--ok); }
.is-warn { color: var(--warn); }
.is-danger { color: var(--danger); }
.su__notes-head { position: sticky; top: 0; z-index: 1; display: flex; align-items: baseline; justify-content: space-between; gap: var(--space-3); padding: var(--space-4) 0 var(--space-2); background: var(--surface); font-size: var(--text-sm); }
.su__markdown { font-size: var(--text-sm); line-height: 1.6; overflow-wrap: anywhere; }
.su__markdown :deep(p), .su__markdown :deep(ul), .su__markdown :deep(ol) { margin: 0 0 var(--space-2); }
.su__markdown :deep(ul), .su__markdown :deep(ol) { padding-left: 1.5em; }
.su__markdown :deep(h1), .su__markdown :deep(h2), .su__markdown :deep(h3), .su__markdown :deep(h4) { margin: var(--space-3) 0 var(--space-2); font-size: var(--fs-section); }
.su__markdown :deep(pre) { padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); overflow-x: auto; white-space: pre; }
.su__markdown :deep(code) { font-size: 0.95em; }
.su__markdown :deep(table) { border-collapse: collapse; margin-bottom: var(--space-2); }
.su__markdown :deep(th), .su__markdown :deep(td) { border: 1px solid var(--line); padding: 4px 8px; }
.su__progress { display: grid; gap: var(--space-4); }
.su__steps { margin: 0; padding: 0; list-style: none; display: flex; flex-wrap: wrap; gap: var(--space-5); font-size: var(--text-sm); }
.su__steps li { display: inline-flex; align-items: center; gap: 6px; color: var(--text-3); }
.su__steps li.is-done { color: var(--ok); }
.su__steps li.is-running { color: var(--text); font-weight: 600; }
.su__steps li.is-failed { color: var(--danger); }
.su__result { margin: 0; display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-2); font-size: var(--text-sm); font-weight: 550; }
.su__inline { display: inline-flex; gap: var(--space-2); }
.su__log { margin: 0; padding: var(--space-3); list-style: none; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); display: grid; gap: 4px; }
.su__log li { display: flex; gap: 10px; }
.su__log li.is-warn { color: var(--warn); }
.su__sp { flex: 1; }
.su__spin { animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
