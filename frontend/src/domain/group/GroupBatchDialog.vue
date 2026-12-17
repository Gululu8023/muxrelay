<script setup lang="ts">
import { TriangleAlert } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { UButton, UDialog, UField, UNotice, USegmented, USelect } from '@/ui'
import { deleteAccountGroup, disableAccountGroup, enableAccountGroup, getAccountGroup, updateAccountGroup } from '@/api/modules/groups'
import type { AccountGroup, FastMode } from '@/api/modules/groups'
import BatchSummary from '@/patterns/BatchSummary.vue'
import BatchResults from '@/patterns/BatchResults.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import { useBatchQueue } from '@/patterns/useBatchQueue'
import { fmtUpdated } from '@/utils/format'
import { ApiError } from '@/api/request'
import { formatNumber, t } from '@/i18n'

type GroupBatchAction = 'edit' | 'enable' | 'disable' | 'delete'
type Choice = 'keep' | 'allow' | 'deny'

/**
 * 分组批量操作：批量编辑只含策略类字段（加速策略、图片生成、子代理），名称、颜色与模型权限留在单个分组编辑。
 * 启用与停用按显式目标状态执行，已处于目标状态的分组不提交；删除跳过被密钥引用的分组并在摘要中说明。
 * 逐个提交：编辑沿用分组底稿的名称、描述与颜色，未修改的策略字段省略（服务端保留现值）。
 * 版本冲突时只自动重试能安全合并的编辑；仍有冲突或结果未知时由操作者核对。删除前若最新版本已被密钥引用则直接判为失败。
 */
const props = defineProps<{ items: AccountGroup[] | null, action: GroupBatchAction }>()
const emit = defineEmits<{ close: [], saved: [ids: string[]] }>()
const fast = ref<'keep' | FastMode>('keep'), image = ref<Choice>('keep'), subagents = ref<Choice>('keep'), noChange = ref(false)
const queue = useBatchQueue<AccountGroup>({
  id: group => group.id,
  label: group => group.name,
  onSaved: ids => emit('saved', ids),
  read: async (group, signal) => {
    try { return await getAccountGroup(group.id, { signal, silent: true }) }
    catch (cause) { if (props.action === 'delete' && cause instanceof ApiError && cause.status === 404) return 'gone'; throw cause }
  },
  inspect: latest => props.action === 'delete' && latest.clientKeyCount > 0 ? t('console.group.deleteBlocked') : undefined,
  settled: latest => matchesChanges(latest),
  canRetry: (original, latest) => matchesChanges(latest, original),
})
const { items: results, chosen, started, busy, stopped, halt, reading, awaiting, showChooseHint, discarding } = queue
async function close() {
  if (await queue.confirmClose()) emit('close')
}

const groups = computed(() => props.items ?? [])
const skippedGroups = computed(() => groups.value.filter(group => props.action === 'delete' ? group.clientKeyCount > 0 : props.action === 'enable' ? group.enabled : props.action === 'disable' ? !group.enabled : false))
watch(() => props.items, () => {
  fast.value = 'keep'; image.value = 'keep'; subagents.value = 'keep'; noChange.value = false
  const skipped = new Set(skippedGroups.value.map(group => group.id))
  queue.reset(groups.value.filter(group => !skipped.has(group.id)))
}, { immediate: true })
watch([fast, image, subagents], () => { noChange.value = false })

const summaryGroups = computed(() => (['enabled', 'disabled'] as const).map(key => ({ key, label: t('console.' + key), count: groups.value.filter(group => group.enabled === (key === 'enabled')).length })).filter(entry => entry.count))
const summaryItems = computed(() => groups.value.map(group => ({ id: group.id, label: group.name, group })))
const skippedHint = computed(() => skippedGroups.value.length ? t(props.action === 'delete' ? 'console.group.batch.boundSkipped' : 'console.group.batch.alreadyInState', { count: formatNumber(skippedGroups.value.length) }) : '')
const description = computed(() => skippedHint.value || undefined)
// 未提交的分组列在结果末尾并注明原因，结果总数与所选一致。
const excluded = computed(() => skippedGroups.value.map(group => ({ id: group.id, label: group.name, reason: t(props.action === 'delete' ? 'console.group.deleteBlocked' : 'console.batch.states.settled') })))
// 首次提交写具体动作；之后只提交勾选的待决项。
const actionLabel = computed(() => started.value ? t('console.batch.submitChosen', { count: chosen.value.size }) : t('console.group.batch.submit.' + props.action))
const choiceOptions = computed(() => (['keep', 'allow', 'deny'] as const).map(value => ({ value, label: t('console.group.batch.choices.' + value) })))
const fastOptions = computed(() => [{ value: 'keep', label: t('console.group.batch.choices.keep') }, ...(['default', 'enabled', 'ultrafast', 'disabled'] as const).map(value => ({ value, label: t('console.group.fast.' + value) }))])
const changes = computed(() => ({
  ...(fast.value !== 'keep' ? { fastMode: fast.value } : {}),
  ...(image.value !== 'keep' ? { allowImageGeneration: image.value === 'allow' } : {}),
  ...(subagents.value !== 'keep' ? { allowSubagents: subagents.value === 'allow' } : {}),
}))

// 全部达到目标时无需提交；重试还允许目标字段保持原值，名称、描述和颜色沿用最新版本。
function matchesChanges(latest: AccountGroup, original?: AccountGroup) {
  if (props.action === 'enable' || props.action === 'disable') return latest.enabled === (props.action === 'enable') || latest.enabled === original?.enabled
  return props.action === 'edit' && Object.entries(changes.value).every(([key, value]) => {
    const field = key as keyof AccountGroup
    return latest[field] === value || (!!original && latest[field] === original[field])
  })
}
async function run() {
  if (props.action === 'edit' && !Object.keys(changes.value).length) { noChange.value = true; return }
  await queue.execute(async ({ entity: group }, signal) => {
    const command = { id: group.id, expectedUpdatedAt: group.updatedAt }
    if (props.action === 'delete') await deleteAccountGroup(command, { signal, silent: true })
    else if (props.action === 'enable') await enableAccountGroup(command, { signal, silent: true })
    else if (props.action === 'disable') await disableAccountGroup(command, { signal, silent: true })
    else await updateAccountGroup({ ...command, name: group.name, description: group.description, color: group.color, ...changes.value }, { signal, silent: true })
  })
}
/** 冲突核对差异：只列本次会改的字段，左侧为最新值、右侧为将提交的值；删除不比较字段。 */
function policyView(group: AccountGroup, apply: boolean) {
  const target = apply ? { ...group, ...changes.value } : group
  if (props.action === 'enable' || props.action === 'disable') return { enabled: apply ? props.action === 'enable' : group.enabled }
  if (props.action !== 'edit') return null
  return Object.fromEntries(Object.keys(changes.value).map(key => [key, key === 'fastMode' ? t('console.group.fast.' + target.fastMode) : target[key as keyof AccountGroup]]))
}
const compareLabels = computed(() => ({ enabled: t('console.key.status'), fastMode: t('console.group.fastLabel'), allowImageGeneration: t('console.group.vad6f190968'), allowSubagents: t('console.group.vdfee6f98d7') }))
</script>
<template>
  <UDialog :open="!!items" :title="t('console.group.batch.titles.' + action)" :description="description" size="sm" @close="close">
    <div class="gb">
      <template v-if="!started">
        <UNotice v-if="action === 'delete'" tone="warn">{{ t('console.group.deleteHint') }}</UNotice>
        <UNotice v-else-if="action === 'disable'" tone="warn">{{ t('console.group.toggleHint') }}</UNotice>
        <BatchSummary :title="t('console.group.batch.selectedCount', { count: groups.length })" :groups="summaryGroups" :items="summaryItems">
          <template #item="{ item }"><i class="gb__swatch" :style="{ '--g': item.group.color }" /><span class="gb__name">{{ item.label }}</span></template>
          <template #meta="{ item }"><span v-if="action === 'delete' && item.group.clientKeyCount > 0" class="gb__blocked">{{ t('console.group.deleteBlocked') }}</span><span v-else :class="{ faint: !item.group.enabled }">{{ t(item.group.enabled ? 'console.enabled' : 'console.disabled') }}</span></template>
        </BatchSummary>
        <fieldset v-if="action === 'edit'" class="gb__form" :disabled="busy">
          <UField :label="t('console.group.fastLabel')" :error="noChange ? t('console.group.batch.noChange') : undefined"><USelect v-model="fast" :options="fastOptions" :aria-label="t('console.group.fastLabel')" /></UField>
          <UField :label="t('console.group.vad6f190968')"><USegmented v-model="image" class="gb__seg" :options="choiceOptions" :aria-label="t('console.group.vad6f190968')" /></UField>
          <UField :label="t('console.group.vdfee6f98d7')"><USegmented v-model="subagents" class="gb__seg" :options="choiceOptions" :aria-label="t('console.group.vdfee6f98d7')" /></UField>
        </fieldset>
      </template>
      <template v-else>
        <BatchResults :items="results" :selectable="queue.selectable" :selected="chosen" :halt="halt" :compare="action !== 'delete'" :excluded="excluded" @toggle="queue.toggle" @choose-conflicts="queue.chooseConflicts">
          <template #meta="{ item }"><template v-if="item.latest && (item.state === 'conflict' || item.state === 'unknown')"> · {{ fmtUpdated(item.latest.updatedAt) }}</template></template>
          <template #details="{ item }">
            <ReconcilePanel v-if="item.state === 'conflict' || item.state === 'unknown'" compact :loading="item.reading" :error="item.readError" :renamed-to="item.latest && item.latest.name !== item.label ? item.latest.name : undefined" @retry="queue.readLatest(item)">
              <ConfigComparison v-if="item.latest && policyView(item.latest, false)" :original="item.state === 'conflict' ? policyView(item.entity, false) : undefined" :before="policyView(item.latest, false)" :after="policyView(item.latest, true)" :labels="compareLabels" compact caption="" />
            </ReconcilePanel>
          </template>
        </BatchResults>
      </template>
    </div>
    <template #footer>
      <span v-if="showChooseHint" class="faint gb__hint">{{ t('console.batch.chooseHint') }}</span>
      <span v-else-if="started && discarding" class="gb__hint is-warn"><TriangleAlert :size="13" />{{ t('console.batch.discardHint', { count: discarding }) }}</span>
      <UButton v-if="busy" :disabled="stopped" @click="queue.stop()">{{ t('console.key.stop') }}</UButton>
      <UButton v-else @click="close">{{ t(started ? 'console.close' : 'console.cancel') }}</UButton>
      <UButton v-if="!started || awaiting.length" :variant="action === 'delete' ? 'danger' : 'primary'" :loading="busy" :disabled="!results.length || reading || (started && !chosen.size)" @click="run">{{ actionLabel }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
.gb { display: grid; gap: var(--space-4); }
.gb__form { display: grid; gap: var(--space-4); min-width: 0; margin: 0; padding: 0; border: 0; }
.gb__swatch { flex: none; width: 14px; height: 14px; border-radius: 4px; background: var(--g); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 8%); }
.gb__name { overflow: hidden; text-overflow: ellipsis; }
.gb__blocked { color: var(--warn); }
.gb__hint { margin-right: auto; font-size: var(--text-xs); }
/* 有未勾选的待决项时提示会放弃，用警示色 */
.gb__hint.is-warn { display: inline-flex; align-items: center; gap: 4px; color: var(--warn); }
.gb__seg { display: flex; width: 100%; }
.gb__seg :deep(.u-seg__item) { flex: 1; justify-content: center; }
</style>
