<script setup lang="ts">
import { CircleAlert, CircleCheck, ListChecks, LoaderCircle, X } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { UButton, UNotice, UProgress } from '@/ui'
import { backupActive, useTaskState } from '@/composables/useTaskState'
import ImportTasksDialog from '@/domain/account/ImportTasksDialog.vue'
import AccountCreateDialog from '@/domain/account/AccountCreateDialog.vue'
import ProxyTestResults from '@/domain/proxy/ProxyTestResults.vue'
import { useProxyTasks } from '@/domain/proxy/useProxyTasks'
import { t } from '@/i18n'

const expanded = ref(true), focused = ref<string | null>(null), creating = ref(false), detailOpen = ref(false)
const tracked = new Set<string>(), dismissed = ref(new Set<string>()), mountedAt = Date.now()
const router = useRouter(), route = useRoute()
const proxyTasks = useProxyTasks()
const { selected: selectedProxyTask } = proxyTasks
const proxyRows = computed(() => proxyTasks.tasks.value.find(task => task.id === selectedProxyTask.value)?.rows ?? [])
const { imports: importRows, backups: backupRows, checks, checkError, importError: error, backupError, refresh } = useTaskState()
watch(importRows, value => { for (const task of value) if (!task.finishedAt || Date.parse(task.createdAt) >= mountedAt) tracked.add(task.taskId) })
const tasks = computed(() => [
  // 检测页自带实时进度，不再用浮层重复显示并遮挡详情窗口的操作。
  ...(route.name === 'quality' ? [] : checks.value).map(row => ({ id: row.id, kind: 'quality' as const, state: 'running',
    title: t(row.module === 'drawing' ? 'quality.drawing' : 'quality.title') + ' · ' + (row.accountName.trim() || row.accountId),
    detail: row.model + ' · ' + (row.status === 'queued' ? t('quality.queued') : row.completed + '/' + row.total),
    progress: row.completed / row.total * 100,
  })),
  ...importRows.value.filter(task => tracked.has(task.taskId)).map(task => ({
  id: task.taskId, kind: 'import' as const, title: t('console.account.tasks'),
  detail: t('console.tasks.progress', { complete: task.counts.succeeded + task.counts.failed + task.counts.unknown + task.counts.skipped, total: task.total, failed: task.counts.failed, unknown: task.counts.unknown, skipped: task.counts.skipped }),
  progress: task.total ? (task.total - task.counts.pending - task.counts.running) / task.total * 100 : 0,
  state: !task.finishedAt ? 'running' : task.counts.failed || task.counts.unknown || task.counts.skipped ? 'failed' : 'done',
  })),
  ...backupRows.value.map(record => ({ id: 'backup:' + record.id, kind: 'backup' as const,
    title: t('console.backup.records'), detail: t('console.backup.status.' + record.status),
    progress: backupActive(record) ? null : 100, state: record.status === 'failed' ? 'failed' : backupActive(record) ? 'running' : 'done',
  })),
  ...proxyTasks.tasks.value.map(task => {
    const completed = task.rows.filter(row => !['pending', 'running'].includes(row.state)).length
    return { id: task.id, kind: 'proxy' as const, title: t('console.proxy.results'),
      detail: t('console.tasks.progress', { complete: completed, total: task.rows.length, failed: task.rows.filter(row => row.state === 'failed').length, unknown: task.rows.filter(row => row.state === 'unknown').length, skipped: task.rows.filter(row => row.state === 'skipped').length }),
      progress: task.rows.length ? completed / task.rows.length * 100 : null,
      state: completed < task.rows.length ? 'running' : task.rows.some(row => row.state !== 'ok') ? 'failed' : 'done',
    }
  }),
].filter(task => !dismissed.value.has(task.id)))
const running = computed(() => tasks.value.filter(task => task.state === 'running').length)
function open(task: typeof tasks.value[number]) {
  if (task.kind === 'quality') {
    const row = checks.value.find(r => r.id === task.id)
    if (row) void router.push({ name: 'quality', query: { task: row.taskId, run: row.id } })
    return
  }
  if (task.kind === 'proxy') selectedProxyTask.value = task.id
  else if (task.kind === 'backup') void router.push({ name: 'backup' })
  else { focused.value = task.id; detailOpen.value = true }
}
function dismiss(id: string) { dismissed.value.add(id); if (proxyTasks.tasks.value.some(task => task.id === id)) proxyTasks.dismiss(id) }
function imported(id: string) { tracked.add(id); focused.value = id; refresh() }
function closeCreate() { creating.value = false; detailOpen.value = true; refresh() }
</script>

<template>
  <div v-if="tasks.length" class="tt">
    <button type="button" class="tt__head" :aria-expanded="expanded" @click="expanded = !expanded">
      <ListChecks :size="15" />
      <span>{{ t('console.tasks.v4c46c90439') }}</span>
      <span class="tt__count num">{{ running ? t('console.tasks.v21eaf3a48e', { value0: running }) : t('console.backup.status.completed') }}</span>
    </button>
    <UNotice v-if="error || backupError || checkError" tone="danger">{{ error || backupError || checkError }} <UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></UNotice><ul v-show="expanded">
      <li v-for="task in tasks" :key="task.id">
        <CircleAlert v-if="task.state === 'failed'" :size="15" class="is-danger" />
        <CircleCheck v-else-if="task.state === 'done'" :size="15" class="is-ok" />
        <LoaderCircle v-else :size="15" class="tt__spin" />
        <button type="button" class="tt__main" @click="open(task)">
          <div class="tt__title">{{ task.title }}</div>
          <UProgress :value="task.progress" :tone="task.state === 'failed' ? 'danger' : task.state === 'done' ? 'ok' : 'accent'" />
          <div class="tt__detail faint">{{ task.detail }}</div>
        </button>
        <button v-if="task.state !== 'running'" type="button" class="tt__x" :aria-label="t('console.tasks.v629aa1d4eb')" @click="dismiss(task.id)"><X :size="13" /></button>
      </li>
    </ul>
  </div>
  <ImportTasksDialog :open="detailOpen" :focus-id="focused" @close="detailOpen = false; refresh()" @retry="detailOpen = false; creating = true" />
  <AccountCreateDialog :open="creating" @close="closeCreate" @saved="refresh" @imported="imported" />
  <ProxyTestResults :open="selectedProxyTask !== null" :rows="proxyRows" @close="selectedProxyTask = null" />
</template>

<style scoped>
.tt {
  position: fixed; right: var(--space-4); bottom: var(--space-4); z-index: var(--z-toast); width: 320px;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-2); overflow: hidden;
}
.tt__head { display: flex; align-items: center; gap: 8px; width: 100%; height: 38px; padding: 0 var(--space-3); border: 0; background: var(--surface-2); color: var(--text); font-weight: 600; cursor: pointer; }
.tt__count { margin-left: auto; font-size: var(--text-xs); font-weight: 500; color: var(--text-2); }
ul { margin: 0; padding: 0; list-style: none; max-height: 260px; overflow: auto; }
li { display: flex; gap: 10px; align-items: flex-start; padding: var(--space-3); border-top: 1px solid var(--line); }
li > svg { margin-top: 2px; flex: none; }
.tt__main { border: 0; padding: 0; background: none; color: inherit; text-align: start; cursor: pointer; flex: 1; min-width: 0; display: grid; gap: 6px; }
.tt__title { font-weight: 550; font-size: var(--text-sm); }
.tt__detail { font-size: var(--text-xs); }
.tt__x { border: 0; background: none; color: var(--text-3); cursor: pointer; }
.is-ok { color: var(--ok); }
.is-danger { color: var(--danger); }
.tt__spin { color: var(--accent); animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
