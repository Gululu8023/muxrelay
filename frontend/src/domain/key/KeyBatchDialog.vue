<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import { KeyRound, TriangleAlert } from '@lucide/vue'
import GroupPicker from '@/domain/shared/GroupPicker.vue'
import GroupSwatches from '@/domain/shared/GroupSwatches.vue'
import BatchSummary from '@/patterns/BatchSummary.vue'
import BatchResults from '@/patterns/BatchResults.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import { configObject, sameConfig } from '@/patterns/mergeConfig'
import { useBatchQueue } from '@/patterns/useBatchQueue'
import { fmtUpdated } from '@/utils/format'
import { batchUpdateApiKeys, getApiKey } from '@/api/modules/keys'
import type { ApiKey, KeyBatchChanges } from '@/api/modules/keys'
import { t } from '@/i18n'

/**
 * 批量编辑密钥：只含适合统一设置的策略字段——限额、账号池、上游身份是否跟随全局。
 * 状态由批量栏的启用与停用处理；独立身份配置与安装种子按密钥各自配置，只在单把编辑中修改。
 * 所有字段默认保持现值：限额留空不改、填 0 表示不限；跟随全局提交 null，清除独立身份配置并保留原种子。
 * 逐把提交，版本冲突时只自动重试能安全合并的编辑；仍有冲突或结果未知时由操作者核对。
 */
const props = defineProps<{ items: ApiKey[] | null }>()
const emit = defineEmits<{ close: [], saved: [ids: string[]] }>()
const amounts = ['dailyLimitUsd', 'weeklyLimitUsd', 'thirtyDayLimitUsd', 'lifetimeLimitUsd'] as const
const rates = ['maxConcurrency', 'requestsPerMinute'] as const
const limits = [...amounts, ...rates] as const
type Limit = typeof limits[number]
const limitLabels: Record<Limit, string> = { dailyLimitUsd: 'daily', weeklyLimitUsd: 'weekly', thirtyDayLimitUsd: 'thirtyDay', lifetimeLimitUsd: 'lifetime', maxConcurrency: 'concurrency', requestsPerMinute: 'rpm' }
const providers = ['openai', 'anthropic'] as const
type Provider = typeof providers[number]
const values = ref<Record<Limit, string>>({ dailyLimitUsd: '', weeklyLimitUsd: '', thirtyDayLimitUsd: '', lifetimeLimitUsd: '', maxConcurrency: '', requestsPerMinute: '' })
const scope = ref<'preserve' | 'all' | 'groups'>('preserve'), groups = ref<string[]>([])
const pickedGroups = ref<Array<{ id: string, name: string, color?: string }>>([])
const identity = ref<Record<Provider, 'preserve' | 'inherit'>>({ openai: 'preserve', anthropic: 'preserve' })
const error = ref('')
// 提交 null 时服务端保留最新安装种子。其余覆盖按各平台的原始字段比较，不能只比较显示的身份模式。
function profileOverride(key: ApiKey, provider: Provider) {
  const profile = key.providerRequestProfileOverrides[provider]
  if (!profile) return null
  const inherit = Object.keys(profile).length === 1 && configObject(profile.inherit) ? profile.inherit : null
  const { installationSeed: _seed, ...fields } = inherit ?? profile
  if (!inherit) return fields
  return Object.keys(fields).length ? { inherit: fields } : null
}
function inheritsGlobal(key: ApiKey, provider: Provider) {
  return profileOverride(key, provider) === null
}
const queue = useBatchQueue<ApiKey>({
  id: key => key.id,
  label: key => key.name,
  onSaved: ids => emit('saved', ids),
  read: (key, signal) => getApiKey(key.id, { signal, silent: true }),
  settled: latest => matchesChanges(latest),
  canRetry: (original, latest) => matchesChanges(latest, original),
})
const { items: results, chosen, started, busy, stopped, halt, reading, awaiting, showChooseHint, discarding } = queue
async function close() {
  if (await queue.confirmClose()) emit('close')
}
watch(() => props.items, items => {
  queue.reset(items ?? [])
  pickedGroups.value = []
  if (!items) return
  values.value = { dailyLimitUsd: '', weeklyLimitUsd: '', thirtyDayLimitUsd: '', lifetimeLimitUsd: '', maxConcurrency: '', requestsPerMinute: '' }
  scope.value = 'preserve'; groups.value = []; identity.value = { openai: 'preserve', anthropic: 'preserve' }
  error.value = ''
}, { immediate: true })
watch([values, scope, groups, identity], () => { error.value = '' }, { deep: true })
const inheriting = computed(() => providers.filter(provider => identity.value[provider] === 'inherit'))
const summaryGroups = computed(() => (['enabled', 'disabled'] as const).map(key => ({ key, label: t('console.' + key), count: (props.items ?? []).filter(item => item.enabled === (key === 'enabled')).length })).filter(entry => entry.count))
// 首次提交为保存；之后只提交勾选的待决项。
const actionLabel = computed(() => started.value ? t('console.batch.submitChosen', { count: chosen.value.size }) : t('console.save'))

/** 由表单得到本次修改；不写任何状态，提交与冲突核对共用，保证对比显示的就是实际提交的值。 */
function buildChanges(): { patch: KeyBatchChanges } | { error: string } {
  const next: KeyBatchChanges = {}
  for (const field of limits) {
    const value = values.value[field].trim()
    if (!value) continue
    if (field !== 'maxConcurrency' && field !== 'requestsPerMinute') {
      if (!/^\d{1,10}(\.\d{1,10})?$/.test(value)) return { error: t('console.key.amountInvalid') }
      next[field] = value
    } else {
      if (!/^\d+$/.test(value) || !Number.isSafeInteger(Number(value))) return { error: t('console.key.integerInvalid') }
      next[field] = Number(value)
    }
  }
  if (scope.value !== 'preserve') {
    if (scope.value === 'groups' && !groups.value.length) return { error: t('console.key.groupsRequired') }
    next.groupIds = scope.value === 'all' ? [] : [...groups.value]
  }
  if (inheriting.value.length) next.providerRequestProfileOverrides = Object.fromEntries(inheriting.value.map(provider => [provider, null]))
  if (!Object.keys(next).length) return { error: t('console.key.bulk.noChange') }
  return { patch: next }
}
function changes(): KeyBatchChanges | null {
  const result = buildChanges()
  if ('error' in result) { error.value = result.error; return null }
  return result.patch
}
// 金额最多有十位小数，比较和显示都只去掉多余的零，避免浮点舍入掩盖差异。
function limitValue(value: string | number) {
  const [whole = '', fraction = ''] = String(value).split('.')
  return [whole.replace(/^0+(?=\d)/, ''), fraction.replace(/0+$/, '')].filter(Boolean).join('.')
}
// 全部达到目标时无需提交；只有重试时才允许部分字段仍是原值。
function matchesChanges(latest: ApiKey, original?: ApiKey) {
  const result = buildChanges()
  if ('error' in result) return false
  const { patch } = result
  for (const field of limits) {
    const target = patch[field]
    if (target === undefined) continue
    const current = limitValue(latest[field])
    if (current !== limitValue(target) && (!original || current !== limitValue(original[field]))) return false
  }
  if (patch.groupIds) {
    const ids = latest.groups.map(group => group.id).sort()
    if (!sameConfig(ids, [...patch.groupIds].sort()) && (!original || !sameConfig(ids, original.groups.map(group => group.id).sort()))) return false
  }
  return inheriting.value.every(provider => inheritsGlobal(latest, provider)
    || (!!original && sameConfig(profileOverride(latest, provider), profileOverride(original, provider))))
}
// 冲突核对差异：只列本次会改的字段，左侧为最新值、右侧为将提交的值；限额 0 表示不限，分组显示名称。
// 各行回读时间可能不同，同一 ID 的名称和颜色以本行最新分组为准。
function compareItem(latest: ApiKey, original: ApiKey) {
  const knownGroups = new Map([...original.groups, ...pickedGroups.value, ...latest.groups].map(group => [group.id, group]))
  return ([field]: string[], value: unknown) => {
    if (field !== 'groups' || typeof value !== 'string') return
    const group = knownGroups.get(value)
    return { label: group?.name ?? value, color: group?.color }
  }
}
const compareFormat = ([field]: string[], value: unknown) => field === 'groups' && Array.isArray(value) && !value.length ? t('console.key.allAccounts') : undefined
const limitText = (value: string | number) => { const text = limitValue(value); return text === '0' ? t('console.unlimited') : text }
function compareView(key: ApiKey, submit: boolean) {
  const result = buildChanges()
  if ('error' in result) return {}
  const patch = result.patch, view: Record<string, unknown> = {}
  for (const field of limits) if (field in patch) view[field] = limitText(submit ? patch[field]! : key[field])
  // 按 ID 排序后比较，名称与颜色由 compareItem 显示
  if (patch.groupIds) view.groups = [...(submit ? patch.groupIds : key.groups.map(group => group.id))].sort()
  for (const provider of inheriting.value) view[provider] = t(submit || inheritsGlobal(key, provider) ? 'console.key.bulk.inherit' : 'console.key.reconcileCustom')
  return view
}
const compareLabels = computed(() => ({ ...Object.fromEntries(limits.map(field => [field, field === 'requestsPerMinute' ? 'RPM' : t('console.key.' + limitLabels[field])])), groups: t('console.key.scope'), openai: 'OpenAI', anthropic: 'Anthropic' }))
async function save() {
  error.value = ''
  const patch = changes()
  if (!patch) return
  // 逐把调用已有事务命令，部分字段在服务端合并；版本检查失败不影响其他已确认成功的项。
  await queue.execute(async ({ entity: key }, signal) => {
    await batchUpdateApiKeys({ ...patch, ids: [key.id], expectedUpdatedAt: { [key.id]: key.updatedAt } }, { signal, silent: true })
  })
}
</script>
<template>
  <UDialog :open="!!items" :title="t('console.key.bulk.title')" :description="t('console.key.bulk.hint')" size="md" @close="close">
    <div class="kb">
      <template v-if="!started">
        <BatchSummary :title="t('console.key.selectedCount', { count: results.length })" :groups="summaryGroups" :items="results">
          <template #item="{ item }"><KeyRound :size="15" class="key-icon" /><span class="key-name">{{ item.label }}</span></template>
          <template #meta="{ item }"><span v-if="!item.entity.enabled" class="faint">{{ t('console.disabled') }}</span><GroupSwatches v-if="item.entity.groups.length" :groups="item.entity.groups" labeled /><span v-else>{{ t('console.key.allAccounts') }}</span></template>
        </BatchSummary>
        <!-- 与单项编辑同一结构：分区标题 + 标签在上的网格 -->
        <fieldset :disabled="busy" class="kb__form">
          <UFormSection :title="t('console.key.bulk.sections.limits')">
            <!-- 金额与速率放在同一网格，行距一致；分成两个网格时组间距会比行距小 -->
            <UFormGrid>
              <UField v-for="field in [...amounts, ...rates]" :key="field" :label="t('console.key.' + limitLabels[field])">
                <UInput v-model="values[field]" :aria-label="t('console.key.' + limitLabels[field])" :placeholder="t('console.key.bulk.keepPlaceholder')" mono>
                  <template v-if="field !== 'maxConcurrency' && field !== 'requestsPerMinute'" #icon><span class="kb__unit">$</span></template>
                </UInput>
              </UField>
            </UFormGrid>
          </UFormSection>
          <UFormSection :title="t('console.key.bulk.sections.access')">
            <UFormGrid>
              <UField :label="t('console.key.scope')" span>
                <USegmented v-model="scope" class="kb__seg" :options="[{ value: 'preserve', label: t('console.key.bulk.preserve') }, { value: 'all', label: t('console.key.allAccounts') }, { value: 'groups', label: t('console.key.groupAccounts') }]" :aria-label="t('console.key.scope')" />
              </UField>
              <div v-if="scope === 'groups'" class="kb__picker"><GroupPicker v-model="groups" v-model:picked="pickedGroups" :active="!!items && scope === 'groups'" :disabled="busy" /></div>
            </UFormGrid>
          </UFormSection>
          <UFormSection :title="t('console.key.identity')">
            <UFormGrid>
              <UField v-for="provider in providers" :key="provider" :label="provider === 'openai' ? 'OpenAI' : 'Anthropic'">
                <USegmented v-model="identity[provider]" class="kb__seg" :options="[{ value: 'preserve', label: t('console.key.bulk.preserve') }, { value: 'inherit', label: t('console.key.bulk.inherit') }]" :aria-label="provider === 'openai' ? 'OpenAI' : 'Anthropic'" />
              </UField>
              <UNotice v-if="inheriting.length" tone="warn" class="kb__wide">{{ t('console.key.bulk.inheritHint') }}</UNotice>
            </UFormGrid>
          </UFormSection>
        </fieldset>
        <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
      </template>
      <template v-else>
        <BatchResults :items="results" :selectable="queue.selectable" :selected="chosen" :halt="halt" :compare="true" @toggle="queue.toggle" @choose-conflicts="queue.chooseConflicts">
          <template #meta="{ item }"><template v-if="item.latest && (item.state === 'conflict' || item.state === 'unknown')"> · {{ fmtUpdated(item.latest.updatedAt) }}</template></template>
          <template #details="{ item }">
            <ReconcilePanel v-if="item.state === 'conflict' || item.state === 'unknown'" compact :loading="item.reading" :error="item.readError" :renamed-to="item.latest && item.latest.name !== item.label ? item.latest.name : undefined" @retry="queue.readLatest(item)">
              <ConfigComparison v-if="item.latest" :original="item.state === 'conflict' ? compareView(item.entity, false) : undefined" :before="compareView(item.latest, false)" :after="compareView(item.latest, true)" :labels="compareLabels" :format="compareFormat" :item="compareItem(item.latest, item.entity)" compact caption="" />
            </ReconcilePanel>
          </template>
        </BatchResults>
      </template>
    </div>
    <template #footer>
      <span v-if="showChooseHint" class="faint kb__hint">{{ t('console.batch.chooseHint') }}</span>
      <span v-else-if="started && discarding" class="kb__hint is-warn"><TriangleAlert :size="13" />{{ t('console.batch.discardHint', { count: discarding }) }}</span>
      <UButton v-if="busy" :disabled="stopped" @click="queue.stop()">{{ t('console.key.stop') }}</UButton>
      <UButton v-else @click="close">{{ t(started ? 'console.close' : 'console.cancel') }}</UButton>
      <UButton v-if="!started || awaiting.length" variant="primary" :loading="busy" :disabled="!results.length || reading || (started && !chosen.size)" @click="save">{{ actionLabel }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
.kb { display: grid; gap: var(--space-4); }
.kb__hint { margin-right: auto; font-size: var(--text-xs); }
/* 有未勾选的待决项时提示会放弃，用警示色 */
.kb__hint.is-warn { display: inline-flex; align-items: center; gap: 4px; color: var(--warn); }
.kb__form { display: grid; gap: var(--space-5); min-width: 0; margin: 0; padding: 0; border: 0; }
.kb__unit { color: var(--text-3); font-size: var(--text-sm); }
.kb__seg { display: flex; width: 100%; }
.kb__seg :deep(.u-seg__item) { flex: 1; justify-content: center; }
/* 分组卡片与警告在两栏网格中独占整行 */
.kb__picker, .kb__wide { grid-column: 1 / -1; }
.kb__picker { max-height: 240px; overflow: auto; padding-right: 2px; }
.key-icon { flex: none; color: var(--text-3); }
.key-name { overflow: hidden; text-overflow: ellipsis; }
</style>
