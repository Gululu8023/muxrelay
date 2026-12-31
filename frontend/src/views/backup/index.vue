<script setup lang="ts">
import { Database, Download, Eye, EyeOff, Trash2 } from '@lucide/vue'
import { computed, nextTick, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { ACTION_TONE, UButton, UIconButton, UMenu, UDialog, UEmpty, UInput, UNotice, UPagination, USwitch, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import PageHeader from '@/layout/PageHeader.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import SaveBar from '@/patterns/SaveBar.vue'
import SettingCard from '@/patterns/SettingCard.vue'
import SettingGrid from '@/patterns/SettingGrid.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ReconcileCard from '@/patterns/ReconcileCard.vue'
import { fmtRelative } from '@/utils/format'
import StatusText from '@/domain/shared/StatusText.vue'
import { createBackup, deleteBackup, getBackupDownloadUrl, getBackupRecords, getBackupSettings, testBackupStorage, updateBackupSchedule, updateBackupStorage } from '@/api/modules/backups'
import type { BackupArtifact, BackupRecord, BackupSettingsView, BackupStatus, BackupTriggerKind, ConnectionTestResult, DownloadUrlResult } from '@/api/modules/backups'
import { ApiError } from '@/api/request'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageState, useSavedSnapshot } from '@/composables/usePageCache'
import { backupActive, useTaskState } from '@/composables/useTaskState'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { formatDate, formatNumber, t } from '@/i18n'

const toast = useToast(), controller = new AbortController(), options = { signal: controller.signal, silent: true }
const baseline = useSavedSnapshot<BackupSettingsView>('backup.saved'), latest = ref<BackupSettingsView | null>(null)
const storage = ref({ endpoint: '', region: '', bucket: '', accessKeyId: '', prefix: '', forcePathStyle: false }), secret = ref('')
const schedule = ref({ scheduleEnabled: false, cronExpression: '0 2 * * *', retentionDays: 0, retentionCount: 0 })
const toneUse = ACTION_TONE.use, toneDelete = ACTION_TONE.delete
const showSecret = ref(false)
const busy = ref(false), loading = ref(false), error = ref(''), blocked = ref(false), issue = ref<'conflict' | 'unknown'>('conflict')
type SettingsKind = 'storage' | 'schedule'
const pendingSave = ref<SettingsKind | null>(null)
// 缓存记录最近一次读取的服务端状态，两张表单分别保留自己的编辑起点。密钥输入不进入任何快照。
const storageBase = ref<BackupSettingsView | null>(null), scheduleBase = ref<BackupSettingsView | null>(null)
const reviewBase = computed(() => pendingSave.value === 'storage' ? storageBase.value : scheduleBase.value)
const probeMessage = ref(''), probing = ref(false)
// 错误归属的卡片，null 为整页读取错误；只决定提示显示在哪里。
const errorAt = ref<SettingsKind | null>(null)
// 失败结果只在本页保留，服务端仅记录通过状态；重测、保存或改动配置后作废。
const probeFailure = ref<ConnectionTestResult | null>(null)
const storageFrom = (v: BackupSettingsView) => ({ endpoint: v.endpoint ?? '', region: v.region ?? '', bucket: v.bucket ?? '', accessKeyId: v.accessKeyId ?? '', prefix: v.prefix ?? '', forcePathStyle: v.forcePathStyle })
const scheduleFrom = (v: BackupSettingsView) => ({ scheduleEnabled: v.scheduleEnabled, cronExpression: v.cronExpression ?? '0 2 * * *', retentionDays: v.retentionDays, retentionCount: v.retentionCount })
const storageDiffers = (value: BackupSettingsView) => !!secret.value || JSON.stringify(storage.value) !== JSON.stringify(storageFrom(value))
const scheduleDiffers = (value: BackupSettingsView) => JSON.stringify(schedule.value) !== JSON.stringify(scheduleFrom(value))
const storageDirty = computed(() => !!baseline.value && storageDiffers(baseline.value))
const scheduleDirty = computed(() => !!baseline.value && scheduleDiffers(baseline.value))
watch(storageDirty, dirty => { if (dirty) probeFailure.value = null })
// 服务端只测试已保存的配置，且要求以下各项齐全。
const testable = computed(() => {
  const v = baseline.value
  return !!v && v.hasSecretAccessKey && !storageDirty.value && [v.endpoint, v.region, v.bucket, v.accessKeyId, v.prefix].every(Boolean)
})
/** 按探测阶段说明原因：403 既可能是密钥错误也可能是缺权限，写入阶段无法区分，读取和删除阶段则只可能是权限。 */
function probeReason({ stage, code }: ConnectionTestResult) {
  if (code === 'backup.invalid_config') return t('console.backup.probeReason.config')
  if (code === 'backup.s3_auth_failed') return t('console.backup.probeReason.auth')
  const step = stage === 'putObject' ? 'write' : stage === 'deleteObject' ? 'delete' : 'read'
  return t('console.backup.probeReason.' + step + (code === 'backup.s3_permission_denied' ? 'Denied' : 'Failed'))
}
const ready = computed(() => !!baseline.value?.verified && !storageDirty.value)
const validCount = (n: number) => Number.isInteger(n) && n >= 0 && n <= 4294967295
const scheduleFilled = computed(() => schedule.value.cronExpression.trim().split(/\s+/).length === 5 && validCount(schedule.value.retentionDays) && validCount(schedule.value.retentionCount))
const scheduleValid = computed(() => scheduleFilled.value && (!schedule.value.scheduleEnabled || ready.value))
function mergeDraft<T extends object>(draft: T, before: T, after: T): T {
  return Object.fromEntries(Object.keys(after).map(key => { const k = key as keyof T; return [key, draft[k] === before[k] ? after[k] : draft[k]] })) as T
}
function accept(value: BackupSettingsView, kind?: SettingsKind, keep = false) {
  // 另一张表有草稿时，只有对应配置没变或草稿已经生效才能跟进共享版本，否则下次保存必须单独核对。
  if (!storageBase.value || kind === 'storage' || !storageDirty.value || !storageDiffers(value)) {
    if (kind === 'storage' && keep && storageBase.value) storage.value = mergeDraft(storage.value, storageFrom(storageBase.value), storageFrom(value))
    else { storage.value = storageFrom(value); secret.value = '' }
    storageBase.value = value
  } else if (storageBase.value.storageRevision === value.storageRevision) storageBase.value = value
  if (!scheduleBase.value || kind === 'schedule' || !scheduleDirty.value) {
    schedule.value = kind === 'schedule' && keep && scheduleBase.value
      ? mergeDraft(schedule.value, scheduleFrom(scheduleBase.value), scheduleFrom(value)) : scheduleFrom(value)
    scheduleBase.value = value
  } else {
    // 保存存储会暂停定时备份。原来已启用的开关跟随暂停，保留天数等草稿不能让它重新开启。
    if (scheduleBase.value.storageRevision !== value.storageRevision && scheduleBase.value.scheduleEnabled && !value.scheduleEnabled) {
      schedule.value.scheduleEnabled = false
      scheduleBase.value = { ...scheduleBase.value, scheduleEnabled: false }
    }
    if (!scheduleDiffers(value) || JSON.stringify(scheduleFrom(scheduleBase.value)) === JSON.stringify(scheduleFrom(value))) scheduleBase.value = value
  }
  baseline.value = value; latest.value = null; blocked.value = false; pendingSave.value = null
}
async function load(check = false) {
  if (busy.value || loading.value) return
  loading.value = true; error.value = ''; errorAt.value = null
  try { const value = await getBackupSettings(options); if (!controller.signal.aborted) { if (check) latest.value = value; else accept(value) } }
  catch (cause) { if (!controller.signal.aborted) error.value = operationError(cause) }
  finally { if (!controller.signal.aborted) loading.value = false }
}
if (baseline.value) accept(baseline.value)
void load()
// 两张表单共用版本号。只核对和提交上次保存的那一张，另一张继续保留草稿；连接测试不重放。
const comparedFields = computed(() => pendingSave.value === 'storage' ? Object.keys(storage.value) : pendingSave.value === 'schedule' ? Object.keys(schedule.value) : undefined)
const checkStorageTarget = computed(() => {
  if (pendingSave.value !== 'storage' || !latest.value || !storageBase.value) return false
  const remote = storageFrom(latest.value)
  const merged = mergeDraft(storage.value, storageFrom(storageBase.value), remote)
  // 新密钥不得随合并改投其他目标，服务端已有密钥也不能未经核对改送本地地址。
  const target = secret.value ? storage.value : remote
  return (['endpoint', 'region', 'bucket', 'forcePathStyle', 'accessKeyId'] as const).some(key => merged[key] !== target[key])
})
async function reconcile(keep: boolean) {
  if (!latest.value || busy.value || loading.value) return
  const kind = pendingSave.value, submit = keep && !checkStorageTarget.value
  accept(latest.value, kind ?? undefined, keep)
  error.value = ''
  if (submit && kind && (kind === 'storage' ? storageDirty.value : scheduleDirty.value) && await save(kind)) toast.push(t('console.saved'), 'success')
}
const unknown = (cause: unknown) => !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status))
// 冲突或结果未知时自动读取最新版本，与系统设置页同一卡片式核对；说明只由核对卡片给出。
function block(cause: unknown, kind: SettingsKind) {
  issue.value = cause instanceof ApiError && cause.status === 409 ? 'conflict' : 'unknown'
  blocked.value = unknown(cause)
  pendingSave.value = blocked.value ? kind : null
}
watch(blocked, value => { if (value && !latest.value) void load(true) })
// 对比表回传：已没有待取舍的差异（修改已生效或与最新值相同）时只给一个完成按钮
const resolved = ref(false)
/** 提交一张表单，返回是否已保存。 */
async function save(kind: SettingsKind): Promise<boolean> {
  const base = kind === 'storage' ? storageBase.value : scheduleBase.value
  if (!base || busy.value || loading.value || blocked.value || (kind === 'schedule' && !scheduleValid.value)) return false
  if (base.settingsRevision !== baseline.value?.settingsRevision) {
    pendingSave.value = kind; issue.value = 'conflict'; blocked.value = true
    return false
  }
  busy.value = true; error.value = ''; errorAt.value = kind
  if (kind === 'storage') probeFailure.value = null
  try {
    const expectedRevision = base.settingsRevision
    // Secret 从不进入基线或核对视图；留空省略表示保留，只有用户输入时才替换。
    const result = kind === 'storage'
      ? await updateBackupStorage({ expectedRevision, ...storage.value, ...(secret.value ? { secretAccessKey: secret.value } : {}) }, options)
      : await updateBackupSchedule({ expectedRevision, ...schedule.value }, options)
    if (controller.signal.aborted) return false
    accept(result, kind)
    return true
  } catch (cause) { if (!controller.signal.aborted) { error.value = operationError(cause); block(cause, kind) }; return false }
  finally { if (!controller.signal.aborted) busy.value = false }
}
const changedCards = computed(() => [...(storageDirty.value ? ['storage' as const] : []), ...(scheduleDirty.value ? ['schedule' as const] : [])])
let jump = 0
async function reveal(kind?: SettingsKind) {
  await nextTick()
  if (kind) document.getElementById('setting-backup-' + kind)?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}
function locateNext() { void reveal(changedCards.value[jump++ % changedCards.value.length]) }
/** 保存栏位于页面底部，失败时把出错的卡片滚入视野。 */
function reject(message: string) { error.value = message; errorAt.value = 'schedule'; void reveal('schedule') }
/**
 * 存储先于计划保存：两者是独立接口且共用版本号，存储变更还会让服务端暂停计划，顺序不能颠倒。
 * 前一张失败即停止；已保存的不回滚，剩余修改留在保存栏，重试时只提交这一部分。
 */
async function saveAll() {
  if (busy.value || loading.value || blocked.value) return
  if (scheduleDirty.value && !scheduleFilled.value) return reject(t('console.backup.scheduleInvalid'))
  for (const kind of ['storage', 'schedule'] as const) {
    if (!(kind === 'storage' ? storageDirty.value : scheduleDirty.value)) continue
    if (kind === 'schedule' && !scheduleValid.value) return reject(t('console.backup.v99ae2d14f2'))
    if (!await save(kind)) {
      if (error.value && !blocked.value) void reveal(kind)
      return
    }
  }
  toast.push(t('console.saved'), 'success')
}
function undo(kind: SettingsKind) {
  const value = baseline.value
  if (!value || busy.value || blocked.value) return
  if (kind === 'storage') { storage.value = storageFrom(value); secret.value = ''; storageBase.value = value }
  else { schedule.value = scheduleFrom(value); scheduleBase.value = value }
  if (errorAt.value === kind) error.value = ''
}
async function probe() {
  if (busy.value || loading.value || storageDirty.value || blocked.value) return
  busy.value = true; probing.value = true; error.value = ''; errorAt.value = 'storage'; probeMessage.value = ''; probeFailure.value = null
  try {
    const result = await testBackupStorage(options)
    if (controller.signal.aborted) return
    probeMessage.value = result.ok ? t('console.backup.probePassed') : t('console.backup.probeFailed', { reason: probeReason(result) })
    if (!result.ok) probeFailure.value = result
    else toast.push(probeMessage.value, 'success')
    const value = await getBackupSettings(options)
    if (!controller.signal.aborted) accept(value)
  } catch (cause) {
    if (controller.signal.aborted) return
    // 连接测试和后续状态读取是两次请求，读取失败不能否定已有的测试结论，也不能用配置相同推断测试成功。
    error.value = operationError(cause)
    if (probeMessage.value || unknown(cause)) blocked.value = true
  }
  finally { if (!controller.signal.aborted) busy.value = probing.value = false }
}

const page = usePageState('backup.page', 1), pageSize = usePageState('backup.size', 20), status = usePageState('backup.status', ''), trigger = usePageState('backup.trigger', ''), recordBusy = ref(false), recordError = ref(''), uncertain = ref(false), checked = ref(false)
watch([status, trigger], () => { page.value = 1 })
let checkRequested = false
const { data: records, loading: recordsLoading, error: recordsError, refresh } = useRemoteData(signal => {
  const checking = checkRequested; checkRequested = false
  return getBackupRecords({ page: page.value, pageSize: pageSize.value, status: (status.value || undefined) as BackupStatus | undefined, trigger: (trigger.value || undefined) as BackupTriggerKind | undefined }, { signal, silent: true }).then(value => {
    // 只有操作结束或手动重读触发的成功读取才解锁确认，轮询、翻页和普通刷新不能代替核对。
    if (checking && !signal.aborted && uncertain.value) checked.value = true
    return value
  })
}, { cache: 'backup.records', key: () => JSON.stringify([page.value, pageSize.value, status.value, trigger.value]) })
// 摘要独立查询全局最近记录，不能取当前分页；计划以服务端已保存配置为准。
const { data: summary, error: summaryError, refresh: refreshSummary } = useRemoteData(async signal => {
  const opts = { signal, silent: true }
  const [done, failed, settings] = await Promise.all([getBackupRecords({ page: 1, pageSize: 1, status: 'completed' }, opts), getBackupRecords({ page: 1, pageSize: 1, status: 'failed' }, opts), getBackupSettings(opts)])
  return { done: done.items[0] ?? null, failed: failed.items[0] ?? null, settings }
}, { cache: 'backup.summary', key: () => 'summary' })
// 保存、核对或验证后接受的新配置也要同步摘要，不能只等待备份任务变化。
watch(baseline, refreshSummary)
const taskState = useTaskState()
const active = computed(() => taskState.backups.value.some(backupActive))
watch(taskState.backupRevision, () => { refresh(); refreshSummary() })
// 仅当最近一次失败之后没有成功备份时才提示，已恢复的失败留在记录里。
const failedActive = computed(() => !!summary.value?.failed && (!summary.value.done || Date.parse(summary.value.failed.createdAt) > Date.parse(summary.value.done.createdAt)))
function checkRecords() { checkRequested = true; checked.value = false; page.value = 1; status.value = ''; trigger.value = ''; refresh() }
// 结果未知时自动读取最新记录（回到第一页并清空筛选），确认仍须操作者点击「已核对」
watch(uncertain, value => { if (value) checkRecords() })
function acknowledge() { if (!checked.value) return; uncertain.value = false; checked.value = false; recordError.value = ''; pendingDelete.value = null }
const pendingDelete = ref<BackupRecord | null>(null), createOpen = ref(false), expiresInDays = ref(0), download = ref<(DownloadUrlResult & { expiresAt: number }) | null>(null), now = ref(Date.now())
const downloadClock = window.setInterval(() => { now.value = Date.now() }, 1000)
const downloadValid = computed(() => !!download.value && now.value < download.value.expiresAt)
async function run(action: 'create' | 'delete') {
  if (recordBusy.value || uncertain.value || (action === 'create' && (!ready.value || !validCount(expiresInDays.value)))) return
  recordBusy.value = true; recordError.value = ''
  try {
    const record = action === 'create'
      ? await createBackup({ expiresInDays: expiresInDays.value }, options)
      : pendingDelete.value ? await deleteBackup({ backupId: pendingDelete.value.id }, options) : null
    if (record && !controller.signal.aborted) taskState.trackBackup(record)
    if (!controller.signal.aborted) { toast.push(t(action === 'create' ? 'console.backup.queued' : 'console.backup.deleteAccepted'), 'success'); createOpen.value = false; pendingDelete.value = null; refresh(); refreshSummary() }
  } catch (cause) { if (!controller.signal.aborted) { recordError.value = operationError(cause); uncertain.value = unknown(cause); checked.value = false } }
  finally { if (!controller.signal.aborted) recordBusy.value = false }
}
async function prepareDownload(row: BackupRecord, artifact: BackupArtifact) {
  if (recordBusy.value) return
  recordBusy.value = true; recordError.value = ''; download.value = null
  try { const result = await getBackupDownloadUrl({ backupId: row.id, artifact }, options); if (!controller.signal.aborted) { now.value = Date.now(); download.value = { ...result, expiresAt: now.value + result.expiresInSeconds * 1000 } } }
  catch (cause) { if (!controller.signal.aborted) recordError.value = operationError(cause) }
  finally { if (!controller.signal.aborted) recordBusy.value = false }
}
const columns = computed<TableColumn[]>(() => ['id', 'status', 'objectKey', 'sizeBytes', 'expiresAt', 'triggerKind', 'createdAt', 'actions'].map(key => ({ key, label: key === 'actions' ? '' : key === 'id' ? t('console.backup.records') : t('console.backup.columns.' + key), width: key === 'id' ? '14%' : key === 'status' ? '96px' : key === 'sizeBytes' || key === 'expiresAt' ? '90px' : key === 'triggerKind' ? '80px' : key === 'createdAt' ? '190px' : key === 'actions' ? '104px' : undefined, kind: key === 'actions' ? 'actions' : key === 'sizeBytes' ? 'number' : key === 'createdAt' ? 'time' : undefined })))
const { confirm } = useConfirm()
onBeforeRouteLeave(async () => !busy.value && !recordBusy.value && (!(storageDirty.value || scheduleDirty.value) || await confirm(t('console.backup.unsaved'))))
onScopeDispose(() => { controller.abort(); clearInterval(downloadClock); secret.value = ''; download.value = null })
</script>
<template>
  <div class="page-flow"><div class="bk">
    <PageHeader :title="t('console.backup.title')" :description="t('console.backup.description')" />
    <UNotice v-if="(error && !errorAt && !blocked) || summaryError" tone="danger">{{ (!blocked && !errorAt && error) || summaryError }}</UNotice>
    <UNotice v-if="failedActive" tone="danger">{{ t('console.backup.lastFailure', { time: formatDate(summary!.failed!.createdAt), reason: summary!.failed!.errorMessage ?? summary!.failed!.errorCode ?? t('common.values.unknown') }) }}</UNotice>
    <ReconcileCard v-if="blocked && !pendingSave" :title="t('console.backup.probe')" :description="probeMessage || t('console.backup.probeUnknown')" :updated-at="latest?.updatedAt">
      <ReconcilePanel :loading="loading" :error="error" @retry="load(true)">
        <template v-if="latest">
          <StatusText :tone="latest.verified ? 'ok' : 'warn'">{{ t(latest.verified ? 'console.backup.currentVerified' : 'console.backup.currentUnverified') }}</StatusText>
          <div class="bk__decide"><UButton variant="primary" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton></div>
        </template>
      </ReconcilePanel>
    </ReconcileCard>
    <ReconcileCard v-else-if="blocked" :title="t(issue === 'unknown' ? 'console.reconcile.unknownTitle' : 'console.reconcile.title')" :description="resolved ? undefined : t(issue === 'unknown' ? 'console.reconcile.unknownNotice' : 'console.reconcile.conflictNotice')" :updated-at="latest?.updatedAt">
      <ReconcilePanel :loading="loading" :error="error" @retry="load(true)">
        <template v-if="latest && reviewBase">
          <ConfigComparison v-model:resolved="resolved" :keep-hint="!checkStorageTarget" kind="backup" :fields="comparedFields" :pending-secret="pendingSave === 'storage' && !!secret" :baseline="{ ...storageFrom(reviewBase), ...scheduleFrom(reviewBase) }" :before="{ ...storage, ...schedule }" :after="{ ...storageFrom(latest), ...scheduleFrom(latest) }" caption="" />
          <UNotice v-if="checkStorageTarget" tone="warn">{{ t('console.backup.checkTarget') }}</UNotice>
          <UNotice v-else-if="pendingSave === 'storage' && secret" tone="warn">{{ t('console.backup.pendingSecret') }}</UNotice>
          <div class="bk__decide">
            <UButton v-if="resolved" variant="primary" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton>
            <template v-else><UButton @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
          </div>
        </template>
      </ReconcilePanel>
    </ReconcileCard>
    <UButton v-if="!baseline" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <template v-if="baseline">
      <SettingCard id="backup-storage" :title="t('console.backup.storage')" :description="t('console.backup.v3d117d904e')" flush :changed="storageDirty" @undo="undo('storage')">
        <template #status>
          <StatusText v-if="probeFailure" tone="danger">{{ t('console.backup.probeBad') }}</StatusText>
          <StatusText v-else-if="ready" tone="ok">{{ t('console.backup.verified') }}</StatusText>
        </template>
        <template #actions>
          <span :title="testable ? undefined : t('console.backup.probeNeedsSave')"><UButton size="sm" :loading="probing" :disabled="!testable || busy || loading || blocked" @click="probe">{{ t('console.backup.probe') }}</UButton></span>
        </template>
        <div v-if="!blocked && (probeFailure || (error && errorAt === 'storage'))" class="bk__note">
          <UNotice v-if="error && errorAt === 'storage'" tone="danger">{{ error }}</UNotice>
          <UNotice v-else-if="probeFailure" tone="danger"><span :title="[probeFailure.stage, probeFailure.code, probeFailure.message].filter(Boolean).join(' · ')">{{ t('console.backup.probeFailed', { reason: probeReason(probeFailure) }) }}</span></UNotice>
        </div>
        <div v-if="storageDirty && baseline.scheduleEnabled && !blocked" class="bk__note"><UNotice tone="warn">{{ t('console.backup.pauseHint') }}</UNotice></div>
        <!-- 外部存储凭据独立归属；保存仍由显式按钮执行，阻止原生表单提交。 -->
        <form id="backup-storage" name="backup-storage" autocomplete="off" novalidate @submit.prevent>
        <fieldset :disabled="busy || loading"><SettingGrid>
        <SettingRow id="st-ep" :label="t('console.backup.fields.endpoint')" :description="t('console.backup.v28a6ed959c')" required full>
          <UInput v-model="storage.endpoint" name="backup-s3-endpoint" type="url" class="is-xl" placeholder="https://<account_id>.r2.cloudflarestorage.com" :aria-label="t('console.backup.fields.endpoint')" mono />
        </SettingRow>
        <SettingRow id="st-region" :label="t('console.backup.fields.region')" :description="t('console.backup.va3f33c928b')" required><UInput v-model="storage.region" name="backup-s3-region" class="is-wide" :aria-label="t('console.backup.fields.region')" mono /></SettingRow>
        <SettingRow id="st-bucket" :label="t('console.backup.fields.bucket')" required><UInput v-model="storage.bucket" name="backup-s3-bucket" class="is-wide" :aria-label="t('console.backup.fields.bucket')" mono /></SettingRow>
        <SettingRow id="st-prefix" :label="t('console.backup.fields.prefix')" :description="t('console.backup.v831da35cad')" required><UInput v-model="storage.prefix" name="backup-s3-object-prefix" class="is-wide" :aria-label="t('console.backup.fields.prefix')" mono /></SettingRow>
        <SettingRow id="st-key" :label="t('console.backup.fields.accessKeyId')" required><UInput v-model="storage.accessKeyId" name="backup-s3-access-key-id" class="is-wide" :aria-label="t('console.backup.fields.accessKeyId')" mono /></SettingRow>
        <SettingRow id="st-secret" :label="t('console.backup.fields.secret')" required>
          <UInput v-model="secret" name="backup-s3-secret-access-key" class="is-wide" :type="showSecret ? 'text' : 'password'" autocomplete="new-password" :placeholder="t(baseline!.hasSecretAccessKey ? 'console.backup.secretKeep' : 'console.backup.secretRequired')" :aria-label="t('console.backup.fields.secret')" mono><template #suffix><button type="button" class="bk__eye" :aria-label="showSecret ? t('console.auth.hide') : t('console.auth.show')" @click="showSecret = !showSecret"><EyeOff v-if="showSecret" :size="14" /><Eye v-else :size="14" /></button></template></UInput>
        </SettingRow>
        <SettingRow id="st-path" :label="t('console.backup.fields.forcePathStyle')" :description="t('console.backup.vddd9e897d4')"><USwitch v-model="storage.forcePathStyle" :label="t('console.backup.fields.forcePathStyle')" /></SettingRow>
        </SettingGrid></fieldset>
        </form>
      </SettingCard>

      <SettingCard id="backup-schedule" :title="t('console.backup.schedule')" :description="t('console.backup.vce3645a804')" flush :changed="scheduleDirty" @undo="undo('schedule')">
        <template #status>
          <StatusText v-if="summary?.settings.nextRunAt" tone="ok">{{ t('console.backup.nextBackup', { time: formatDate(summary.settings.nextRunAt) }) }}</StatusText>
        </template>
        <div v-if="error && errorAt === 'schedule' && !blocked" class="bk__note"><UNotice tone="danger">{{ error }}</UNotice></div>
        <fieldset :disabled="busy || loading"><SettingGrid>
        <SettingRow id="pl-on" :label="t('console.backup.fields.scheduleEnabled')" :description="ready ? t('console.backup.v695d010426') : t('console.backup.v99ae2d14f2')"><USwitch v-model="schedule.scheduleEnabled" :label="t('console.backup.fields.scheduleEnabled')" :disabled="!ready && !schedule.scheduleEnabled" /></SettingRow>
        <SettingRow id="pl-cron" :label="t('console.backup.fields.cronExpression')" :description="!scheduleFilled ? t('console.backup.cronHint') : (schedule.scheduleEnabled ? t('console.backup.v04958e8e98') : t('console.backup.v1537e88a8a'))" :dimmed="!schedule.scheduleEnabled"><UInput v-model="schedule.cronExpression" class="is-wide" :disabled="!schedule.scheduleEnabled" :aria-label="t('console.backup.fields.cronExpression')" mono /></SettingRow>
        <SettingRow id="pl-days" :label="t('console.backup.fields.retentionDays')" :description="t('console.backup.v50e9908153')"><UInput :model-value="String(schedule.retentionDays)" type="number" align="end" :unit="t('console.units.days')" unlimited-hint :aria-label="t('console.backup.fields.retentionDays')" mono @update:model-value="v => (schedule.retentionDays = v.trim() ? Number(v) : NaN)" /></SettingRow>
        <SettingRow id="pl-copies" :label="t('console.backup.fields.retentionCount')" :description="t('console.backup.vfbfdf5b65c')"><UInput :model-value="String(schedule.retentionCount)" type="number" align="end" :unit="t('console.units.copies')" unlimited-hint :aria-label="t('console.backup.fields.retentionCount')" mono @update:model-value="v => (schedule.retentionCount = v.trim() ? Number(v) : NaN)" /></SettingRow>
        </SettingGrid></fieldset>
      </SettingCard>

    </template>
    <UNotice v-if="recordError || recordsError" tone="danger">{{ recordsError || recordError }}</UNotice>
    <UNotice v-if="uncertain" tone="warn">{{ t(checked ? 'console.backup.unknownResult' : 'console.backup.readBeforeCheck') }}<template #actions><UButton v-if="!checked" size="sm" :loading="recordsLoading" @click="checkRecords">{{ t('console.reconcile.retry') }}</UButton><UButton v-else size="sm" @click="acknowledge">{{ t('console.backup.checked') }}</UButton></template></UNotice>
    <ListPanel :fill="false" height="auto" :title="t('console.backup.records')" :count="records?.page.total" :description="t('console.backup.recordsHint')">
      <template #actions><StatusText v-if="summary?.done" class="bk__last" tone="ok" :title="formatDate(summary.done.createdAt)">{{ t('console.backup.lastSuccess', { when: fmtRelative(Date.parse(summary.done.createdAt)) ?? '' }) }}</StatusText><UButton variant="primary" size="sm" :disabled="recordBusy || active || !ready || uncertain" @click="createOpen = true">{{ t('console.backup.create') }}</UButton></template>
      <UTable :columns="columns" :rows="records?.items ?? []" :loading="recordsLoading" :interactive="false">
        <template #cell-id="{ row }"><span class="mono">{{ row.id }}</span></template><template #cell-status="{ row }"><StatusText :tone="row.status === 'completed' ? 'ok' : row.status === 'failed' ? 'danger' : 'warn'">{{ t('console.backup.status.' + row.status) }}</StatusText><p v-if="row.errorCode" class="faint">{{ row.errorCode }}</p><p v-if="row.status === 'deleting' && row.errorMessage" class="bk__err">{{ row.errorMessage }} · {{ formatDate(row.updatedAt) }}</p></template>
        <template #cell-objectKey="{ row }"><div class="bk__f"><span v-if="row.status === 'failed'" class="bk__err">{{ row.errorMessage ?? row.errorCode ?? '—' }}</span><span v-else class="mono">{{ row.objectKey }}</span><span v-if="row.privacyStore && row.status === 'completed'" class="faint">{{ t('console.backup.hasPrivacy') }}</span></div></template>
        <template #cell-sizeBytes="{ row }">{{ row.sizeBytes === null ? t('common.values.unknown') : formatNumber(Math.round(row.sizeBytes / 104857.6) / 10) + ' MB' }}</template>
        <template #cell-expiresAt="{ row }"><span v-if="row.expiresAt" class="mono">{{ formatDate(row.expiresAt) }}</span><template v-else>{{ t('console.backup.noExpiry') }}</template></template>
        <template #cell-createdAt="{ row }"><span :title="formatDate(row.createdAt)">{{ fmtRelative(Date.parse(row.createdAt)) }}</span></template>
        <template #cell-triggerKind="{ row }">{{ t('console.backup.trigger.' + row.triggerKind) }}</template>
        <template #cell-actions="{ row }"><div class="row-actions"><UMenu v-if="row.status === 'completed' && row.privacyStore" :items="[{ key: 'database', label: t('console.backup.downloadDatabase'), icon: Database }, { key: 'privacyStore', label: t('console.backup.downloadPrivacy'), icon: EyeOff }]" @select="artifact => prepareDownload(row, artifact as BackupArtifact)"><template #trigger="{ toggle, open }"><UIconButton :label="t('console.backup.download')" size="sm" :tone="toneUse" :disabled="recordBusy" :pressed="open" @click="toggle"><Download :size="15" /></UIconButton></template></UMenu><UIconButton v-else :label="t('console.backup.downloadDatabase')" size="sm" :tone="toneUse" :disabled="row.status !== 'completed' || recordBusy" @click="prepareDownload(row, 'database')"><Download :size="15" /></UIconButton><UIconButton :label="t('console.delete')" size="sm" :tone="toneDelete" :disabled="!['completed', 'failed'].includes(row.status) || recordBusy || uncertain" @click="pendingDelete = row"><Trash2 :size="15" /></UIconButton></div></template>
        <template #empty><UEmpty :title="t('console.backup.empty')" /></template>
      </UTable><template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="records?.page.total ?? 0" :disabled="recordsLoading" /></template>
    </ListPanel>
    <UDialog :open="createOpen" :title="t('console.backup.create')" @close="!recordBusy && (createOpen = false)"><SettingRow id="backup-expiry" :label="t('console.backup.fields.expiresInDays')" :description="t('console.backup.retentionHint')"><UInput :model-value="Number.isFinite(expiresInDays) ? String(expiresInDays) : ''" type="number" min="0" :aria-label="t('console.backup.fields.expiresInDays')" @update:model-value="value => expiresInDays = value.trim() ? Number(value) : NaN" /></SettingRow><UNotice v-if="recordError" tone="danger">{{ recordError }}</UNotice><template #footer><UButton :disabled="recordBusy" @click="createOpen = false">{{ t('console.cancel') }}</UButton><UButton variant="primary" :loading="recordBusy" :disabled="uncertain || !validCount(expiresInDays)" @click="run('create')">{{ t('console.backup.create') }}</UButton></template></UDialog>
    <UDialog :open="!!pendingDelete" :title="t('console.backup.delete')" @close="!recordBusy && (pendingDelete = null)"><UNotice tone="warn">{{ t('console.backup.deleteHint') }}</UNotice><p class="mono">{{ pendingDelete?.objectKey }}</p><UNotice v-if="recordError" tone="danger">{{ recordError }}</UNotice><template #footer><UButton :disabled="recordBusy" @click="pendingDelete = null">{{ t('console.cancel') }}</UButton><UButton variant="danger" :loading="recordBusy" :disabled="uncertain" @click="run('delete')">{{ t('console.delete') }}</UButton></template></UDialog>
    <UDialog :open="!!download" :title="t('console.backup.download')" @close="download = null"><p>{{ t('console.backup.downloadHint') }}</p><a v-if="downloadValid && download" :href="download.url" target="_blank" rel="noreferrer noopener" :download="download.fileName">{{ download.fileName }}</a><UNotice v-else tone="warn">{{ t('console.backup.downloadExpired') }}</UNotice><template #footer><UButton @click="download = null">{{ t('console.close') }}</UButton></template></UDialog>
  </div>
    <SaveBar :show="changedCards.length > 0" :count="changedCards.length" :saving="busy && !probing" :save-disabled="busy || loading || blocked" :undo-disabled="busy || loading || blocked" @locate="locateNext" @undo="undo('storage'); undo('schedule')" @save="saveAll" />
  </div>
</template>
<style scoped>
/* 给底部保存栏留出空间，与系统设置页一致 */
.page-flow { padding-bottom: 96px; }
.bk { width: 100%; display: grid; gap: var(--space-4); align-content: start; }
.bk__note { padding: var(--space-3) var(--pad-card); border-bottom: 1px solid var(--line); }
.bk__g { margin-top: var(--space-3); }
.bk__decide { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: var(--space-2); }
.bk__eye { display: grid; place-items: center; border: 0; background: none; color: var(--text-3); cursor: pointer; }
.bk__f { display: grid; line-height: 1.35; }
.bk__f .faint { font-size: var(--text-xs); }
fieldset { border: 0; margin: 0; padding: 0; min-width: 0; } pre { max-height: 240px; overflow: auto; font-size: var(--text-xs); }
.bk__err { color: var(--danger); font-size: var(--text-sm); }
/* 窄屏标题栏放不下，让位给创建按钮，成功时间仍可在记录中查看 */
@media (max-width: 760px) { .bk__last { display: none; } }
</style>

