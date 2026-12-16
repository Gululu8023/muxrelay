<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute } from 'vue-router'
import { LockOpen } from '@lucide/vue'
import { ACTION_TONE, UButton, UIconButton, UNotice, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardLocks } from '@/api/modules/guard'
import type { GuardDispositionTarget } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import { formatDate, t } from '@/i18n'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import GuardRecords from './GuardRecords.vue'
import GuardDispositionDialog from './GuardDispositionDialog.vue'
import { guardListKey, remainingLabel, useGuardState } from './state'

/**
 * 事件处置单页：限制生效的事件随事件列表排在最前。
 * 触发记录已超过保留期的限制不在事件列表中，单独以可展开的提示列出，仍可解除。
 */
const route = useRoute(), state = useGuardState(), toast = useToast()
const { data: locks, pending, error, refresh: refreshLocks } = useRemoteData(async signal => {
  void state.asOf.value
  const protocol = state.query.value.protocol, options = { signal, silent: true }
  const locks = await getGuardLocks({ page: 1, pageSize: 100, protocol }, options)
  // 先读完所有当前限制再筛选孤立项；分页期间发生解除、到期或新增时须重新核对，不能交付缺页快照。
  for (let page = 2; locks.items.length < locks.total; page++) {
    if (signal.aborted) return locks
    const next = await getGuardLocks({ page, pageSize: locks.pageSize, protocol }, options)
    if (next.total !== locks.total) throw new Error(t('console.conflict'))
    locks.items.push(...next.items)
  }
  if (new Set(locks.items.map(item => item.id)).size !== locks.total) throw new Error(t('console.conflict'))
  return locks
}, { key: () => state.query.value.protocol })
const orphans = computed(() => (locks.value?.items ?? []).filter(item => !item.record_available).map(item => ({ ...item, lockId: item.id, id: String(item.id) })))
const columns = computed<TableColumn[]>(() => [
  { key: 'key', label: t('console.guard.key'), width: '20%' },
  { key: 'protocol', label: t('console.guard.lockColumns.protocol'), width: '120px' },
  { key: 'request_id', label: t('console.guard.lockColumns.request_id'), minWidth: '200px' },
  { key: 'scope', label: t('guardWorkflow.columns.scope'), width: '160px' },
  { key: 'expires_at', label: t('guardWorkflow.columns.remaining'), width: '120px' },
  { key: 'actions', label: '', width: '88px', kind: 'actions' },
])
const releasing = ref<(typeof orphans.value)[number] | null>(null)
const targets = computed<GuardDispositionTarget[]>(() => releasing.value ? [{ requestId: releasing.value.request_id, revision: releasing.value.review_revision, lockId: releasing.value.lockId, lockRevision: releasing.value.revision }] : [])
function released() { releasing.value = null; toast.push(t('console.guard.released'), 'success'); refreshLocks(); state.refreshRange() }
</script>
<template>
  <div class="ge">
    <UNotice v-if="error" tone="danger">{{ error }} <UButton :loading="pending" @click="refreshLocks">{{ t('console.retry') }}</UButton></UNotice>
    <details v-if="orphans.length" class="ge__orphans">
      <summary>{{ t('guardWorkflow.orphanRestrictions', { count: orphans.length }) }}</summary>
      <UTable :columns="columns" :rows="orphans" :interactive="false">
        <template #cell-key="{ row }">{{ row.client_key_name ?? row.client_key_id }}</template>
        <template #cell-protocol="{ row }"><ProviderMark :provider="row.protocol" /></template>
        <template #cell-request_id="{ row }"><span class="mono">{{ row.request_id }}</span></template>
        <template #cell-scope="{ row }">{{ t('guardWorkflow.scopes.' + row.scope) }}</template>
        <template #cell-expires_at="{ row }"><span :title="formatDate(row.expires_at)">{{ remainingLabel(row.expires_at) }}</span></template>
        <template #cell-actions="{ row }"><div class="row-actions"><UIconButton :label="t('guardWorkflow.actions.release')" size="sm" :tone="ACTION_TONE.toggle" :disabled="pending || !!error" @click="releasing = row"><LockOpen :size="15" /></UIconButton></div></template>
      </UTable>
    </details>
    <GuardRecords :key="guardListKey(route.query)" events-only />
    <GuardDispositionDialog :targets="targets" action="release" :snapshot="locks" :pending="pending" :check-error="error" :context="releasing ? [releasing.client_key_name ?? releasing.client_key_id, releasing.protocol, t('guardWorkflow.scopes.' + releasing.scope)].join(' · ') : undefined" @close="releasing = null" @saved="released" @check="refreshLocks" />
  </div>
</template>
<style scoped>
.ge { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--space-4); }
.ge__orphans { flex: none; padding: var(--space-3) var(--space-4); border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); }
.ge__orphans summary { cursor: pointer; color: var(--text-2); font-size: var(--text-sm); }
.ge__orphans[open] summary { margin-bottom: var(--space-3); }
</style>
