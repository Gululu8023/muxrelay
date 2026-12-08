<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { LockOpen } from '@lucide/vue'
import { UButton, UDialog, UEmpty, UIconButton, UNotice, UPagination, USegmented, UTable, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardProfiles, getGuardLocks, releaseGuardLock } from '@/api/modules/guard'
import type { GuardLocks } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { useGuardState } from './state'
import { t, formatDate, formatNumber } from '@/i18n'
import { fmtRelative } from '@/utils/format'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
const state = useGuardState(), toast = useToast(), view = usePageState<'profiles' | 'locks'>('guard.profiles.view', 'profiles'), page = usePageState('guard.profiles.page', 1), pageSize = usePageState('guard.profiles.size', 20)
usePageScope('guard.profiles', () => state.scope.value, page)
const selected = ref<GuardLocks['items'][number] | null>(null), busy = ref(false), mutationError = ref(''), needsCheck = ref(false)
const controller = new AbortController()
onScopeDispose(() => controller.abort())
watch([view, pageSize, () => state.query.value.protocol], () => { page.value = 1 })
const { data, loading, error, refresh } = useRemoteData(async signal => {
  void state.asOf.value
  const query = { page: page.value, pageSize: pageSize.value, protocol: state.query.value.protocol }, options = { signal, silent: true }
  return view.value === 'profiles' ? { kind: 'profiles' as const, page: await getGuardProfiles(query, options) } : { kind: 'locks' as const, page: await getGuardLocks(query, options) }
}, { cache: 'guard.profiles', key: () => JSON.stringify([state.scope.value, view.value, page.value, pageSize.value]) })
const profileRows = computed(() => data.value?.kind === 'profiles' ? data.value.page.items.map(row => ({ ...row, id: row.key + '/' + row.protocol })) : [])
const lockRows = computed(() => data.value?.kind === 'locks' ? data.value.page.items.map(row => ({ ...row, lockId: row.id, id: String(row.id) })) : [])
const profileColumns = computed<TableColumn[]>(() => ['key', 'protocol', 'requests', 'blocked', 'warned', 'upstream_rejections', 'cyber_policy_rejections', 'maximum_score', 'last_seen_at'].map(key => ({ key, label: t('console.guard.profileColumns.' + key), width: key === 'key' ? '18%' : key === 'protocol' ? '12%' : key === 'last_seen_at' ? '110px' : undefined, kind: key === 'last_seen_at' ? 'time' : ['key', 'protocol'].includes(key) ? undefined : 'number' })))
const lockColumns = computed<TableColumn[]>(() => ['key', 'protocol', 'request_id', 'expires_at', 'actions'].map(key => ({ key, label: key === 'actions' ? '' : t('console.guard.lockColumns.' + key), width: key === 'key' || key === 'request_id' ? '22%' : key === 'protocol' ? '16%' : key === 'actions' ? '80px' : undefined, kind: key === 'actions' ? 'actions' : undefined })))
function select(row: (typeof lockRows.value)[number]) { selected.value = { ...row, id: row.lockId }; needsCheck.value = false; mutationError.value = '' }
async function release() {
  if (!selected.value || busy.value || needsCheck.value) return
  const signal = controller.signal; busy.value = true; mutationError.value = ''
  try {
    const result = await releaseGuardLock({ id: selected.value.id, revision: selected.value.revision }, { signal, silent: true })
    if (!signal.aborted) {
      if (!result.released) { needsCheck.value = true; mutationError.value = t('console.guard.recheckOperation'); return }
      selected.value = null; toast.push(t('console.guard.released'), 'success'); refresh()
    }
  } catch (cause) { if (!signal.aborted) { mutationError.value = operationError(cause); needsCheck.value = true } }
  finally { if (!signal.aborted) busy.value = false }
}
function check() { selected.value = null; refresh() }
</script>
<template>
  <div class="gp">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <ListPanel>
      <template #toolbar><ListToolbar><template #filters><USegmented v-model="view" :options="[{ value: 'profiles', label: t('console.guard.tabs.profiles') }, { value: 'locks', label: t('console.guard.activeLocks') }]" :aria-label="t('console.guard.tabs.profiles')" /><span class="faint gp__note">{{ t(view === 'profiles' ? 'console.guard.profilesHint' : 'console.guard.locksHint') }}</span></template></ListToolbar></template>
      <UTable v-if="view === 'profiles'" :rows="profileRows" :columns="profileColumns" :loading="loading" :interactive="false">
        <template #cell-key="{ row }">{{ row.client_key_name ?? row.key }}</template><template #cell-protocol="{ row }"><ProviderMark :provider="row.protocol" /></template>
        <template v-for="key in (['requests', 'blocked', 'warned', 'upstream_rejections', 'cyber_policy_rejections'] as const)" :key="key" #[`cell-${key}`]="{ row }"><span class="mono" :class="{ 'is-bad': key === 'blocked' && row[key] > 5 }">{{ formatNumber(row[key]) }}</span></template>
        <template #cell-maximum_score="{ row }"><UValue :value="row.maximum_score" /></template><template #cell-last_seen_at="{ row }"><span :title="formatDate(row.last_seen_at)">{{ fmtRelative(Date.parse(row.last_seen_at)) }}</span></template>
        <template #empty><UEmpty :title="t('console.guard.noProfiles')" /></template>
      </UTable>
      <UTable v-else :rows="lockRows" :columns="lockColumns" :loading="loading" :interactive="false">
        <template #cell-key="{ row }">{{ row.client_key_name ?? row.client_key_id }}</template><template #cell-protocol="{ row }"><ProviderMark :provider="row.protocol" /></template>
        <template #cell-request_id="{ row }"><span class="mono">{{ row.request_id }}</span></template><template #cell-expires_at="{ row }"><span class="num" :title="formatDate(row.expires_at)">{{ formatNumber(Math.max(0, Math.ceil((Date.parse(row.expires_at) - Date.now()) / 60000))) }} {{ t('console.settings.minutes') }}</span></template>
        <template #cell-actions="{ row }"><UIconButton :label="t('console.guard.release')" size="sm" :disabled="busy || loading" @click="select(row)"><LockOpen :size="15" /></UIconButton></template>
        <template #empty><UEmpty :title="t('console.guard.noLocks')" /></template>
      </UTable>
      <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.page.total ?? 0" :disabled="loading" /></template>
    </ListPanel>
    <UDialog :open="!!selected" :title="t('console.guard.release')" :description="t('console.guard.releaseHint')" size="sm" @close="!busy && (selected = null)">
      <p>{{ selected?.request_id }}</p><UNotice v-if="mutationError" tone="danger">{{ mutationError }}</UNotice>
      <template #footer><UButton :disabled="busy" @click="selected = null">{{ t('console.cancel') }}</UButton><UButton v-if="needsCheck" @click="check">{{ t('console.group.checkLatest') }}</UButton><UButton v-else variant="primary" :loading="busy" @click="release">{{ t('console.guard.release') }}</UButton></template>
    </UDialog>
  </div>
</template>
<style scoped>
.gp__note { font-size: var(--text-sm); }
.is-bad { color: var(--danger); font-weight: 650; }
.gp { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--space-3); }
</style>
