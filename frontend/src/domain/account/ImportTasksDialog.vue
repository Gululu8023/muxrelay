<script setup lang="ts">
import { ref, computed, watch, onScopeDispose } from 'vue'
import { CircleAlert, CircleCheck, CircleHelp, LoaderCircle, MinusCircle } from '@lucide/vue'
import StatusText from '@/domain/shared/StatusText.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import type { ImportItemStatus } from '@/api/modules/accounts'
import { UButton, UDialog, UEmpty, UNotice, USegmented, USelect } from '@/ui'
import { getAccountImportTask, stopAccountImportTask } from '@/api/modules/accounts'
import { useTaskState } from '@/composables/useTaskState'
import { useRemoteData } from '@/composables/useRemoteData'
import { operationError } from '@/utils/errors'
import { formatDate, t } from '@/i18n'
const props = defineProps<{ open: boolean, focusId?: string | null }>()
const emit = defineEmits<{ close: [], retry: [] }>()
let controller = new AbortController()
const selected = ref(''), stopping = ref(false), stopError = ref('')
watch([() => props.open, selected], () => {
  controller.abort(); controller = new AbortController()
  stopError.value = ''; stopping.value = false
})
const taskState = useTaskState(), error = taskState.importError, refreshList = taskState.refresh
const tasks = computed(() => ({ items: taskState.imports.value }))
const { data: task, loading, pending: detailPending, error: detailError, refresh } = useRemoteData(signal => {
  if (!props.open || !selected.value) return Promise.resolve(null)
  return getAccountImportTask({ taskId: selected.value }, { signal, silent: true })
}, { key: () => props.open && !!selected.value })
// 切换期间展示上次成功读取的任务，停止和重新导入只允许作用于已切换完成的任务。
const selectedTask = computed(() => task.value?.taskId === selected.value)
watch(() => props.open, open => { if (open) { selected.value = props.focusId ?? ''; void refreshList() } }, { immediate: true })
watch(() => props.focusId, id => { if (props.open && id) selected.value = id })
watch([tasks, () => props.open], ([value, open]) => { if (open && !selected.value) selected.value = value.items[0]?.taskId ?? '' }, { immediate: true })
const options = computed(() => (tasks.value?.items ?? []).map(item => ({ value: item.taskId, label: formatDate(item.createdAt) + ' · ' + item.total })))
// 详情跟随共享任务时钟，不另启一套列表轮询。
watch(taskState.revision, () => { if (props.open && !detailPending.value && selectedTask.value && !task.value?.finishedAt) refresh() })
onScopeDispose(() => controller.abort())
async function stop() {
  if (!task.value || !selectedTask.value || stopping.value) return
  stopping.value = true; stopError.value = ''
  const signal = controller.signal
  try { await stopAccountImportTask({ taskId: task.value.taskId }, { signal, silent: true }); if (!signal.aborted) { refresh(); refreshList() } }
  catch (cause) { if (!signal.aborted) stopError.value = operationError(cause) }
  finally { if (!signal.aborted) stopping.value = false }
}

const view = ref<'attention' | 'all'>('attention')
const counts = computed(() => task.value?.counts ?? { succeeded: 0, failed: 0, unknown: 0, running: 0, pending: 0, skipped: 0 })
const needs = computed(() => counts.value.failed + counts.value.unknown)
const retryable = computed(() => counts.value.failed + counts.value.skipped)
const shown = computed(() => (task.value?.items ?? []).filter(item => view.value === 'all' || ['failed', 'unknown', 'running', 'pending'].includes(item.status)))
const state = computed(() => !task.value?.finishedAt ? task.value?.stopRequested ? 'stopping' : 'running' : task.value.stopRequested ? 'stopped' : 'done')
const STATE = computed(() => ({
  succeeded: { label: t('console.account.import.state.succeeded'), icon: CircleCheck, tone: 'ok' },
  failed: { label: t('console.account.import.state.failed'), icon: CircleAlert, tone: 'danger' },
  unknown: { label: t('console.account.import.state.unknown'), icon: CircleHelp, tone: 'warn' },
  running: { label: t('console.account.import.state.running'), icon: LoaderCircle, tone: 'info' },
  pending: { label: t('console.account.import.state.pending'), icon: MinusCircle, tone: 'neutral' },
  skipped: { label: t('console.account.import.state.skipped'), icon: MinusCircle, tone: 'neutral' },
} as const))
const TASK_LABEL = computed(() => ({ running: t('console.account.v3eda56709c'), done: needs.value ? t('console.account.v26cb78133e') : t('console.account.v15d4dca37b'), stopping: t('console.account.vaf48159f38'), stopped: t('console.account.vf006455e3b') }))
</script>
<template>
  <UDialog :open="open" :title="t('console.account.tasks')" :description="t('console.account.v6882feb432')" size="md" @close="emit('close')">
    <UNotice v-if="error || detailError || stopError" tone="danger">{{ error || detailError || stopError }} <UButton @click="refresh(); refreshList()">{{ t('console.retry') }}</UButton></UNotice>
    <p v-if="loading">{{ t('console.loading') }}</p>
    <UEmpty v-if="!task && !loading" :title="t('console.account.v44da28716e')" :hint="t('console.account.vc598de6150')" />
    <template v-if="task">
      <div class="it__top">
        <USelect v-if="(tasks?.items.length ?? 0) > 1" :model-value="task.taskId" :options="options" :disabled="stopping" :aria-label="t('console.account.v8ca62b571e')" @update:model-value="v => (selected = v)" />
        <StatusText :tone="state === 'running' ? 'info' : needs ? 'warn' : 'ok'">{{ TASK_LABEL[state] }}</StatusText>
        <div class="it__act">
          <UButton v-if="state === 'running'" size="sm" :disabled="stopping || !selectedTask" @click="stop">{{ t('console.account.v9d978c86d1') }}</UButton>
          <UButton v-else-if="retryable && state !== 'stopping'" size="sm" variant="primary" :disabled="!selectedTask" @click="emit('retry')">{{ t('console.account.import.openForm') }}</UButton>
        </div>
      </div>

      <div class="it__bar" role="img" :aria-label="t('console.account.v5b676bd129')">
        <i v-for="s in (['succeeded', 'failed', 'unknown', 'running', 'pending', 'skipped'] as ImportItemStatus[])" v-show="counts[s]" :key="s" :class="`is-${STATE[s].tone}`" :style="{ flex: counts[s] }" />
      </div>
      <p class="faint it__legend">{{ t('console.account.import.state.succeeded') }} {{ counts.succeeded }} {{ t('console.account.v89661a5560') }} {{ counts.failed }} {{ t('console.account.vbdcb92d5b1') }} {{ counts.unknown }} {{ t('console.account.v0e69019df9') }} {{ counts.running + counts.pending + counts.skipped }}</p>

      <UNotice v-if="counts.unknown" tone="warn">{{ t('console.account.import.unknownItems') }}</UNotice>
      <!-- 服务端条目序号从 1 开始，重选提示必须沿用该序号。 -->
      <UNotice v-if="retryable && task.finishedAt" tone="info">{{ t('console.account.import.selectAgain') }} {{ task.items.filter(item => ['failed', 'skipped'].includes(item.status)).map(item => '#' + item.index).join(', ') }}</UNotice>
      <div class="it__filter"><USegmented v-model="view" size="sm" :aria-label="t('console.account.vcb9a4eb789')" :options="[{ label: t('console.account.vbc288c608f'), value: 'attention' }, { label: t('console.all'), value: 'all' }]" /></div>
      <ul class="it__list">
        <li v-for="i in shown" :key="i.index">
          <component :is="STATE[i.status].icon" :size="16" :class="[`is-${STATE[i.status].tone}`, { 'is-spin': i.status === 'running' }]" />
          <span class="mono faint">#{{ i.index + 1 }}</span>
          <ProviderMark :provider="i.provider" :label="false" />
          <span class="it__msg">{{ i.message }}</span>
          <StatusText :tone="STATE[i.status].tone">{{ STATE[i.status].label }}</StatusText>
        </li>
        <li v-if="!shown.length" class="faint it__none">{{ t('console.account.v958cc371e1') }}</li>
      </ul>
    </template>
    <template #footer><UButton variant="primary" @click="emit('close')">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
.it__top { display: flex; align-items: center; gap: var(--space-3); margin-bottom: var(--space-3); }
.it__act { margin-left: auto; }
.it__bar { display: flex; height: 8px; gap: 2px; border-radius: var(--radius-pill); overflow: hidden; background: var(--progress-track); }
.it__bar i { height: 100%; }
.it__bar .is-ok { background: var(--ok-solid); } .it__bar .is-danger { background: var(--danger-solid); } .it__bar .is-warn { background: var(--warn-solid); }
.it__bar .is-info { background: var(--info-solid); } .it__bar .is-neutral { background: var(--line-strong); }
.it__legend { margin-top: 6px; font-size: var(--text-xs); }
.it__filter { margin: var(--space-3) 0 var(--space-2); }
.it__list { margin: 0; padding: 0; list-style: none; }
.it__list li { display: flex; align-items: center; gap: 10px; padding: 8px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.it__msg { flex: 1; min-width: 0; color: var(--text-2); }
.it__none { justify-content: center; border: 0; }
svg.is-ok { color: var(--ok); } svg.is-danger { color: var(--danger); } svg.is-warn { color: var(--warn); } svg.is-info { color: var(--info); } svg.is-neutral { color: var(--text-3); }
.is-spin { animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
