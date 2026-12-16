<script setup lang="ts">
import { ref, watch, computed } from 'vue'
import { TriangleAlert } from '@lucide/vue'
import { UButton, UDialog, UField, UNotice, USegmented } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { batchUpdateAccounts, deleteAccounts, recoverAccount, refreshAccount, getAccountDetail, exportAccounts } from '@/api/modules/accounts'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import DirectorySelect from '@/domain/shared/DirectorySelect.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import GroupSwatches from '@/domain/shared/GroupSwatches.vue'
import BatchSummary from '@/patterns/BatchSummary.vue'
import BatchResults from '@/patterns/BatchResults.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import { useBatchQueue } from '@/patterns/useBatchQueue'
import { fmtUpdated } from '@/utils/format'
import { useProxyNames } from '@/domain/proxy/useProxyNames'
import { accountLabel } from './accountLabel'
import { ApiError } from '@/api/request'
import { t, formatNumber } from '@/i18n'
type Action = 'enable' | 'disable' | 'groups' | 'proxy' | 'recover' | 'refresh' | 'delete' | 'export'
type GroupMode = 'add' | 'remove' | 'replace'

/**
 * 账号批量操作弹窗（启用、停用、设置分组、设置代理、恢复、刷新、导出、删除共用）。
 * 正文顺序：风险警告（删除、导出、恢复、替换分组）→ 所选账号摘要（按本次操作相关的现状分布）→ 参数；执行后同一弹窗显示结果。
 * 设置分组按方式计算每个账号的最终分组：添加与移除只改所选分组，替换才覆盖原有分组，替换为空即清空分组。
 * 版本冲突时只自动重试能安全合并的编辑；仍有冲突或结果未知时由操作者核对。删除时最新版本已不存在即视为完成。
 */
const props = defineProps<{ items: Account[] | null, action: Action }>()
const emit = defineEmits<{ close: [], saved: [ids: string[]] }>()
const groups = ref<string[]>([]), groupMode = ref<GroupMode>('add'), groupsMissing = ref(false)
const pickedGroups = ref<Array<{ id: string, name: string, color?: string }>>([])
const groupsReady = ref(false)
// 空字符串表示直连：与账号编辑一致，用 outboundProxyUrl='' 解除绑定
const proxyId = ref('')
const proxyNames = useProxyNames()
const queue = useBatchQueue<Account>({
  id: account => account.id,
  label: accountLabel,
  onSaved: ids => emit('saved', ids),
  read: async (account, signal) => {
    try { return (await getAccountDetail({ accountId: account.id }, { signal, silent: true })).account }
    catch (cause) { if (props.action === 'delete' && cause instanceof ApiError && cause.status === 404) return 'gone'; throw cause }
  },
  // 最新版本已是目标状态、目标代理或目标分组时无需再提交。直连与摘要同一口径：既未绑定代理记录也没有代理地址；
  // 按地址绑定的账号即使地址相同也不算已绑定目标代理，仍需提交
  settled: latest => {
    if (props.action === 'enable' || props.action === 'disable') return latest.enabled === (props.action === 'enable')
    if (props.action === 'proxy') return proxyId.value ? latest.outboundProxyId === proxyId.value : !latest.outboundProxyId && !latest.outboundProxyEndpoint
    if (props.action !== 'groups') return false
    const current = latest.groups.map(group => group.id), next = finalGroups(latest)
    return current.length === next.length && next.every(id => current.includes(id))
  },
  canRetry: (original, latest) => {
    if (props.action === 'enable' || props.action === 'disable') return latest.enabled === original.enabled
    // 绑定的代理按 ID 判断，只有未绑定记录时才区分旧地址和直连。
    if (props.action === 'proxy') return latest.outboundProxyId === original.outboundProxyId
      && (!!latest.outboundProxyId || latest.outboundProxyEndpoint === original.outboundProxyEndpoint)
    if (props.action !== 'groups') return false
    const before = new Set(original.groups.map(group => group.id)), current = new Set(latest.groups.map(group => group.id))
    // 替换会写入整个集合；增删只核对选中项，其余成员由 finalGroups 基于最新账号保留。
    if (groupMode.value === 'replace') return before.size === current.size && [...before].every(id => current.has(id))
    return groups.value.every(id => current.has(id) === before.has(id) || current.has(id) === (groupMode.value === 'add'))
  },
})
const { items: results, chosen, started, busy, stopped, halt, reading, awaiting, showChooseHint, discarding } = queue
async function close() {
  if (await queue.confirmClose()) emit('close')
}
watch(() => props.items, items => {
  queue.reset(items ?? [])
  pickedGroups.value = []
  groups.value = []; groupMode.value = 'add'; groupsMissing.value = false; proxyId.value = ''
}, { immediate: true })
watch([groups, groupMode], () => { groupsMissing.value = false })
const clearing = computed(() => props.action === 'groups' && groupMode.value === 'replace' && !groups.value.length)
const warning = computed(() => props.action === 'delete' || props.action === 'export' || props.action === 'recover' || clearing.value || (props.action === 'groups' && groupMode.value === 'replace'))
const destructive = computed(() => props.action === 'delete' || clearing.value)

// 摘要分布：启用与停用看当前调度状态，代理看是否直连，其余按平台；分组分布项数多，改在明细每行显示所属分组。
const accounts = computed(() => props.items ?? [])
function count(keys: string[]) { const map = new Map<string, number>(); for (const key of keys) map.set(key, (map.get(key) ?? 0) + 1); return map }
const summaryGroups = computed(() => {
  if (props.action === 'enable' || props.action === 'disable') return [...count(accounts.value.map(item => item.enabled ? 'enabled' : 'disabled'))].map(([key, n]) => ({ key, label: t('console.' + key), count: n }))
  if (props.action === 'groups') return []
  if (props.action === 'proxy') return [...count(accounts.value.map(item => item.outboundProxyId || item.outboundProxyEndpoint ? 'proxy' : 'direct'))].map(([key, n]) => ({ key, label: t(key === 'direct' ? 'console.account.defaultProxy' : 'console.account.proxied'), count: n }))
  return [...count(accounts.value.map(item => item.provider))].map(([key, n]) => ({ key: 'provider:' + key, label: key, count: n }))
})
const unchanged = computed(() => props.action === 'enable' || props.action === 'disable' ? accounts.value.filter(item => item.enabled === (props.action === 'enable')).length : 0)
const description = computed(() => {
  if (warning.value) return unchanged.value ? t('console.account.alreadyInState', { count: formatNumber(unchanged.value) }) : undefined
  // 添加与移除不会覆盖原有分组，说明按方式区分；替换的说明作为置顶警告显示。
  const hint = props.action === 'groups' ? t('console.account.groupModeHints.' + groupMode.value) : t('console.account.actionHint.' + props.action)
  return unchanged.value ? hint + ' · ' + t('console.account.alreadyInState', { count: formatNumber(unchanged.value) }) : hint
})
const warningText = computed(() => props.action === 'groups' ? t(clearing.value ? 'console.account.clearGroupsHint' : 'console.account.actionHint.groups') : t('console.account.actionHint.' + props.action))
// 首次提交写具体动作；之后只提交勾选的待决项。
const actionLabel = computed(() => started.value ? t('console.batch.submitChosen', { count: chosen.value.size }) : clearing.value ? t('console.account.clearAllGroups') : t('console.account.action.' + props.action))

function finalGroups(account: Account) {
  const current = account.groups.map(group => group.id)
  if (groupMode.value === 'replace') return [...groups.value]
  if (groupMode.value === 'add') return [...new Set([...current, ...groups.value])]
  return current.filter(id => !groups.value.includes(id))
}
async function run() {
  if (props.action === 'groups' && !started.value && (!groupsReady.value || (groupMode.value !== 'replace' && !groups.value.length))) { groupsMissing.value = groupsReady.value; return }
  // 服务端每次最多导出 200 个账号；同一文件内的账号共用一次请求结果。
  if (props.action === 'export') return queue.executeBatches(200, async (batch, signal) => {
    const accountIds = batch.map(item => item.id).join(',')
    const value = await exportAccounts({ accountIds, confirm: 'export_sensitive_accounts' }, { signal, silent: true })
    if (signal.aborted) return
    const url = URL.createObjectURL(new Blob([JSON.stringify({ documents: value.documents }, null, 2)], { type: 'application/json' }))
    const link = document.createElement('a'); link.href = url; link.download = value.fileName; link.click(); URL.revokeObjectURL(url)
  })
  await queue.execute(async ({ entity: account }, signal) => {
    if (props.action === 'delete') await deleteAccounts({ provider: account.provider, accountIds: [account.id] }, { signal, silent: true })
    else if (props.action === 'recover') await recoverAccount({ accountId: account.id }, { signal, silent: true })
    else if (props.action === 'refresh') {
      const result = await refreshAccount({ accountId: account.id }, { signal, silent: true })
      if (result.error) return result.error
    } else {
      // 每项单独提交：同批的成功项不重发；版本冲突不妨碍后续独立账号。
      await batchUpdateAccounts({ accountIds: [account.id], expectedUpdatedAt: { [account.id]: account.updatedAt },
        ...(props.action === 'groups' ? { groupIds: finalGroups(account) }
          : props.action === 'proxy' ? (proxyId.value ? { outboundProxyId: proxyId.value } : { outboundProxyUrl: '' })
            : { enabled: props.action === 'enable' }),
      }, { signal, silent: true })
    }
  })
}
/** 冲突核对差异：只列本次会改的字段，左侧为最新值、右侧为将提交的值；删除、导出等操作只显示最新名称与更新时间。 */
function compareView(account: Account, submit: boolean) {
  if (props.action === 'enable' || props.action === 'disable') return { enabled: submit ? props.action === 'enable' : account.enabled }
  if (props.action === 'groups') {
    // 按 ID 排序后比较，分组名称与颜色由 compareItem 显示，避免仅顺序不同被视为修改
    return { groups: [...(submit ? finalGroups(account) : account.groups.map(group => group.id))].sort() }
  }
  if (props.action === 'proxy') {
    const id = submit ? proxyId.value : account.outboundProxyId
    return { proxy: id ? proxyNames.name(id) : (!submit && account.outboundProxyEndpoint) || t('console.account.defaultProxy') }
  }
  return null
}
const compareLabels = computed(() => ({ enabled: t('console.key.status'), groups: t('console.account.groups'), proxy: t('console.account.proxy') }))
// 各行回读时间可能不同，同一 ID 的名称和颜色以本行最新分组为准。
function compareItem(latest: Account, original: Account) {
  const knownGroups = new Map([...original.groups, ...pickedGroups.value, ...latest.groups].map(group => [group.id, group]))
  return ([field]: string[], value: unknown) => {
    if (field !== 'groups' || typeof value !== 'string') return
    const group = knownGroups.get(value)
    return { label: group?.name ?? value, color: group?.color }
  }
}
const compareFormat = ([field]: string[], value: unknown) => field === 'groups' && Array.isArray(value) && !value.length ? t('console.account.noGroups') : undefined
</script>
<template>
  <UDialog :open="!!items" :title="t('console.account.action.' + action)" :description="description" :size="action === 'groups' ? 'md' : 'sm'" @close="close">
    <div class="ag">
      <template v-if="!started">
        <UNotice v-if="warning" tone="warn">{{ warningText }}</UNotice>
        <BatchSummary :title="t('console.account.selectedCount', { count: results.length })" :groups="summaryGroups" :items="results">
          <template #group="{ group }"><ProviderMark v-if="group.key.startsWith('provider:')" :provider="group.label" :size="16" /><template v-else>{{ group.label }}</template></template>
          <template #item="{ item }"><ProviderMark :provider="item.entity.provider" :label="false" :size="16" bare /><span class="ag__name">{{ item.label }}</span></template>
          <template #meta="{ item }">
            <template v-if="action === 'groups'"><GroupSwatches v-if="item.entity.groups.length" :groups="item.entity.groups" /><span v-else>{{ t('console.account.noGroups') }}</span></template>
            <span v-else-if="action === 'proxy'">{{ item.entity.outboundProxyEndpoint || t('console.account.defaultProxy') }}</span>
            <span v-else :class="{ faint: !item.entity.enabled }">{{ t(item.entity.enabled ? 'console.enabled' : 'console.disabled') }}</span>
          </template>
        </BatchSummary>
        <fieldset :disabled="busy">
          <div v-if="action === 'groups'" class="ag__form">
            <UField :label="t('console.account.groupMode')"><USegmented v-model="groupMode" class="ag__mode" :options="(['add', 'remove', 'replace'] as const).map(value => ({ value, label: t('console.account.groupModes.' + value) }))" :aria-label="t('console.account.groupMode')" /></UField>
            <UField :label="t('console.account.groups')" :error="groupsMissing ? t('console.account.groupsRequired') : undefined">
              <div class="ag__picker"><GroupPicker v-model="groups" v-model:picked="pickedGroups" v-model:ready="groupsReady" :active="!!items && action === 'groups'" :disabled="busy" /></div>
            </UField>
          </div>
          <UField v-else-if="action === 'proxy'" :label="t('console.account.proxy')"><DirectorySelect v-model="proxyId" kind="proxies" empty-value="" :empty-label="t('console.account.defaultProxy')" :label="t('console.account.proxy')" :disabled="busy" /></UField>
        </fieldset>
      </template>
      <template v-else>
        <BatchResults :items="results" :selectable="queue.selectable" :selected="chosen" :halt="halt" :compare="['enable', 'disable', 'groups', 'proxy'].includes(action)" @toggle="queue.toggle" @choose-conflicts="queue.chooseConflicts">
          <template #meta="{ item }"><template v-if="item.latest && (item.state === 'conflict' || item.state === 'unknown')"> · {{ fmtUpdated(item.latest.updatedAt) }}</template></template>
          <template #details="{ item }">
            <ReconcilePanel v-if="item.state === 'conflict' || item.state === 'unknown'" compact :loading="item.reading" :error="item.readError" :renamed-to="item.latest && accountLabel(item.latest) !== item.label ? accountLabel(item.latest) : undefined" @retry="queue.readLatest(item)">
              <ConfigComparison v-if="item.latest && compareView(item.latest, false)" :original="item.state === 'conflict' ? compareView(item.entity, false) : undefined" :before="compareView(item.latest, false)" :after="compareView(item.latest, true)" :labels="compareLabels" :format="compareFormat" :item="compareItem(item.latest, item.entity)" compact caption="" />
            </ReconcilePanel>
          </template>
        </BatchResults>
      </template>
    </div>
    <template #footer>
      <span v-if="showChooseHint" class="faint ag__hint">{{ t('console.batch.chooseHint') }}</span>
      <span v-else-if="started && discarding" class="ag__hint is-warn"><TriangleAlert :size="13" />{{ t('console.batch.discardHint', { count: discarding }) }}</span>
      <UButton v-if="busy" :disabled="stopped" @click="queue.stop()">{{ t('console.key.stop') }}</UButton>
      <UButton v-else @click="close">{{ t(started ? 'console.close' : 'console.cancel') }}</UButton>
      <UButton v-if="!started || awaiting.length" :variant="destructive ? 'danger' : 'primary'" :loading="busy" :disabled="!results.length || reading || (started && !chosen.size)" @click="run">{{ actionLabel }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
.ag { display: grid; gap: var(--space-4); }
fieldset { min-width: 0; padding: 0; border: 0; margin: 0; }
.ag__hint { margin-right: auto; font-size: var(--text-xs); }
/* 有未勾选的待决项时提示会放弃，用警示色 */
.ag__hint.is-warn { display: inline-flex; align-items: center; gap: 4px; color: var(--warn); }
.ag__name { overflow: hidden; text-overflow: ellipsis; }
.ag__form { display: grid; gap: var(--space-4); }
.ag__mode { display: flex; width: 100%; }
.ag__mode :deep(.u-seg__item) { flex: 1; justify-content: center; }
/* 分组多时在区域内滚动，不撑高弹窗 */
.ag__picker { max-height: 240px; overflow: auto; padding-right: 2px; }
</style>
