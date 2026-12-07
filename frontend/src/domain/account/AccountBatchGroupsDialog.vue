<script setup lang="ts">
import { ref, watch, computed, onScopeDispose } from 'vue'
import { UButton, UDialog, UNotice } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, deleteAccounts, recoverAccount, refreshAccount, getAccountDetail, exportAccounts } from '@/api/modules/accounts'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import DirectorySelect from '@/domain/shared/DirectorySelect.vue'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { t, formatDate } from '@/i18n'
type Action = 'enable' | 'disable' | 'groups' | 'proxy' | 'recover' | 'refresh' | 'delete' | 'export'
const props = defineProps<{ items: Account[] | null, action: Action }>()
const emit = defineEmits<{ close: [], saved: [ids: string[]] }>()
type Result = { account: Account, state: 'pending' | 'success' | 'failed' | 'conflict' | 'unknown' | 'skipped', message: string, latest?: Account }
const results = ref<Result[]>([]), busy = ref(false), stopped = ref(false), checking = ref('')
const groups = ref<string[]>([]), started = ref(false)
const groupsReady = ref(false)
// 空字符串表示直连：与账号编辑一致，用 outboundProxyUrl='' 解除绑定
const proxyId = ref('')
let controller = new AbortController()
watch(() => props.items, items => {
  controller.abort(); controller = new AbortController(); busy.value = false; stopped.value = false; checking.value = ''
  results.value = (items ?? []).map(account => ({ account, state: 'pending', message: '' })); groups.value = []; proxyId.value = ''; started.value = false
}, { immediate: true })
onScopeDispose(() => controller.abort())
const remaining = computed(() => results.value.filter(item => item.state !== 'success'))
const blocked = computed(() => remaining.value.some(item => item.state === 'conflict' || item.state === 'unknown'))
async function run() {
  if (busy.value || blocked.value || !remaining.value.length || (props.action === 'groups' && !groupsReady.value)) return
  const signal = controller.signal; busy.value = true; stopped.value = false; started.value = true
  const saved: string[] = []
  for (const item of remaining.value) {
    if (signal.aborted || stopped.value) { item.state = 'skipped'; continue }
    const account = item.account
    item.state = 'pending'; item.message = ''
    try {
      if (props.action === 'delete') await deleteAccounts({ provider: account.provider, accountIds: [account.id] }, { signal, silent: true })
      else if (props.action === 'recover') await recoverAccount({ accountId: account.id }, { signal, silent: true })
      else if (props.action === 'refresh') {
        const result = await refreshAccount({ accountId: account.id }, { signal, silent: true })
        if (result.error) { item.state = 'failed'; item.message = result.error; continue }
      } else if (props.action === 'export') {
        const value = await exportAccounts({ accountIds: account.id, confirm: 'export_sensitive_accounts' }, { signal, silent: true })
        if (signal.aborted) return
        const url = URL.createObjectURL(new Blob([JSON.stringify({ documents: value.documents }, null, 2)], { type: 'application/json' }))
        const link = document.createElement('a'); link.href = url; link.download = value.fileName; link.click(); URL.revokeObjectURL(url)
      } else {
        // 每项单独提交：同批的成功项不重发；版本冲突不妨碍后续独立账号。
        await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt },
          ...(props.action === 'groups' ? { groupIds: [...groups.value] }
            : props.action === 'proxy' ? (proxyId.value ? { outboundProxyId: proxyId.value } : { outboundProxyUrl: '' })
              : { enabled: props.action === 'enable' }),
        }, { signal, silent: true })
      }
      item.state = 'success'; saved.push(account.id)
    } catch (cause) {
      const rejected = cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408
      item.state = cause instanceof ApiError && cause.status === 409 ? 'conflict' : rejected ? 'failed' : 'unknown'
      item.message = operationError(cause)
      if (!rejected) stopped.value = true
    }
  }
  if (!signal.aborted) { busy.value = false; if (saved.length) emit('saved', saved) }
}
async function check(item: Result) {
  if (busy.value || checking.value) return
  const signal = controller.signal; checking.value = item.account.id
  try { const value = await getAccountDetail({ accountId: item.account.id }, { signal, silent: true }); if (!signal.aborted) item.latest = value.account }
  catch (cause) {
    if (!signal.aborted) {
      if (props.action === 'delete' && cause instanceof ApiError && cause.status === 404) { item.state = 'success'; item.message = ''; emit('saved', [item.account.id]) }
      else item.message = operationError(cause)
    }
  } finally { if (!signal.aborted) checking.value = '' }
}
function accept(item: Result) { if (item.latest) { item.account = item.latest; item.latest = undefined; item.state = 'pending'; item.message = '' } }
</script>
<template>
  <UDialog :open="!!items" :title="t('console.account.action.' + action)" :size="action === 'groups' || action === 'proxy' ? 'md' : 'lg'" @close="!busy && emit('close')">
    <UNotice tone="warn">{{ t('console.account.actionHint.' + action) }}</UNotice>
    <fieldset :disabled="busy">
      <template v-if="action === 'groups'">
        <GroupPicker v-model="groups" v-model:ready="groupsReady" :active="!!items && action === 'groups'" :disabled="busy" variant="list" />
      </template>
      <div v-else-if="action === 'proxy'" class="ag__proxy"><DirectorySelect v-model="proxyId" kind="proxies" :searchable="false" empty-value="" :empty-label="t('console.account.defaultProxy')" :label="t('console.account.proxy')" :disabled="busy" /></div>
    </fieldset>
    <UNotice v-if="blocked" tone="warn">{{ t('console.account.reconcileHint') }}</UNotice>
    <template v-if="started"><div v-for="item in results" :key="item.account.id" class="ag__result">
      <b>{{ item.account.name }}</b><span>{{ t(item.state === 'conflict' ? 'console.key.bulk.conflict' : 'console.' + item.state) }}</span><p v-if="item.message">{{ item.message }}</p>
      <UButton v-if="item.state === 'conflict' || item.state === 'unknown'" :disabled="busy || !!checking" @click="check(item)">{{ t('console.group.checkLatest') }}</UButton>
      <div v-if="item.latest"><p>{{ item.latest.name }} · {{ formatDate(item.latest.updatedAt) }} · {{ t('console.account.status.' + item.latest.status) }}</p><p>{{ item.latest.groups.map(group => group.name).join(', ') || t('console.account.noGroups') }}</p><UButton @click="accept(item)">{{ t('console.key.bulk.accept') }}</UButton></div>
    </div>
    </template><template #footer><UButton v-if="busy" :disabled="stopped" @click="stopped = true">{{ t('console.key.stop') }}</UButton><UButton v-else @click="emit('close')">{{ t('console.close') }}</UButton><UButton variant="primary" :loading="busy" :disabled="blocked || !remaining.length || (action === 'groups' && !groupsReady)" @click="run">{{ t('console.confirm') }} ({{ remaining.length }})</UButton></template>
  </UDialog>
</template>
<style scoped>
.bg { margin: var(--space-3) 0 0; padding: 0; list-style: none; }
.bg label { display: flex; align-items: center; gap: 10px; padding: 8px 4px; cursor: pointer; border-bottom: 1px solid var(--line); }
.bg i { width: 12px; height: 12px; border-radius: 4px; }

fieldset { padding: 0; border: 0; margin: 0; } .ag__groups { display: flex; flex-wrap: wrap; gap: 12px; padding: 10px 0; } .ag__groups label { display: inline-flex; align-items: center; gap: 6px; }
.ag__proxy { display: grid; margin-top: var(--space-3); }
.ag__result { display: grid; grid-template-columns: 1fr auto; gap: 6px; padding: 10px 0; border-top: 1px solid var(--line); }
.ag__result p, .ag__result > div { grid-column: 1 / -1; }

</style>
