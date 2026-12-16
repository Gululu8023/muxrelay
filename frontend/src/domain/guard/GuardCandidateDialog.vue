<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { UButton, UDialog, UInput, UNotice, USwitch, UTabs } from '@/ui'
import RecordDialog from '@/patterns/RecordDialog.vue'
import RecordStats from '@/patterns/RecordStats.vue'
import PanelSection from '@/patterns/PanelSection.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import SettingList from '@/patterns/SettingList.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import { actOnGuardCandidate, getGuardCandidate, getGuardCandidates, saveGuardCandidate, updateGuardRuleMetadata } from '@/api/modules/guard'
import type { GuardCandidate, GuardRule } from '@/api/modules/guard'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { useToast } from '@/composables/useToast'
import { i18n, t } from '@/i18n'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
const props = defineProps<{ id: number | null, metadataOnly?: boolean, index?: number, total?: number, navigationLoading?: boolean, navigationError?: string }>()
const emit = defineEmits<{ close: [], saved: [], prev: [], next: [], retryNavigation: [] }>()
const { confirm } = useConfirm()
const baseline = ref<GuardCandidate | null>(null), latest = ref<GuardCandidate | null>(null), draft = ref<GuardRule | null>(null), rationale = ref('')
const loading = ref(false), busy = ref(false), error = ref(''), checkedMissing = ref(false)
const recheck = ref<{ conflict: boolean, save: boolean } | null>(null)
const blocked = computed(() => !!recheck.value)
const notice = computed(() => t(recheck.value?.conflict ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice'))
// 对比表回传：已没有待取舍的差异时，底栏只给一个完成按钮（与使用最新版本同一处理）
const resolved = ref(false)
const toast = useToast(), clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
let controller: AbortController | undefined
const blank = (): GuardRule => ({ id: 'custom_' + crypto.randomUUID(), name: '', summary: '', category: '', pattern: '', weight: 50, strict: false, signalOnly: false, allPatterns: [], anyPatterns: [], excludePatterns: [] })
// 首次手工起草也有初值，冲突时未改过的默认值不能覆盖他人刚生成的规则。
const initialRule = ref<GuardRule | null>(null)
function startDraft() { initialRule.value = blank(); draft.value = clone(initialRule.value) }
const status = computed(() => baseline.value?.status ?? 'pending')
const editable = computed(() => !props.metadataOnly && ['pending', 'disabled'].includes(status.value))
const changed = computed(() => !!draft.value && (!baseline.value || !sameConfig(draft.value, baseline.value.rule) || rationale.value !== baseline.value.rationale))
const RULE_FIELDS = ['name', 'summary', 'id', 'pattern', 'category', 'weight', 'strict', 'signalOnly', 'allPatterns', 'anyPatterns', 'excludePatterns', 'rationale'] as const
const RULE_ATOMIC_FIELDS = ['match'] as const
const original = computed(() => ({ ...(baseline.value?.rule ?? initialRule.value), rationale: baseline.value?.rationale ?? '' }))
// 生成、发布等操作须核对候选状态，字段一致不能证明操作已生效。
const comparisonBase = computed(() => recheck.value?.save ? original.value : undefined)
const mine = computed(() => {
  const values = recheck.value?.save && draft.value ? submittedValues(draft.value) : { rule: draft.value, rationale: rationale.value }
  return { ...values.rule, rationale: values.rationale }
})
const current = computed(() => ({ ...latest.value?.rule, rationale: latest.value?.rationale ?? '' }))
// 已发布版本只接受名称与说明，不能以保存元数据的成功提示掩盖其他草稿字段丢失。
const incompatible = computed(() => changed.value && (latest.value?.status === 'dismissed' || (latest.value?.status === 'published' &&
  RULE_FIELDS.some(key => key !== 'name' && key !== 'summary' && !sameConfig(original.value[key], mine.value[key]) && !sameConfig(current.value[key], mine.value[key])))))
// 保留只确认原来的保存命令。新建、状态动作、规则身份变化和切换到另一种保存接口都要重新确认。
const saveOnKeep = computed(() => {
  const base = baseline.value, value = latest.value
  if (!recheck.value?.save || !base?.id || !value || !draft.value || incompatible.value) return false
  return base.id === value.id && base.rule?.id === draft.value.id && value.rule?.id === draft.value.id
    && base.status !== 'dismissed' && value.status !== 'dismissed' && (base.status === 'published') === (value.status === 'published')
})
// 只有同一规则的完整保存可整组保留匹配逻辑。核对表与实际合并共用这三份值，避免把会覆盖的字段列为自动采用。
const matchComparison = computed(() => {
  const base = baseline.value, value = latest.value
  if (!saveOnKeep.value || props.metadataOnly || !base?.rule || base.status === 'published' || !draft.value || !value?.rule) return
  const values = submittedValues(draft.value)
  return {
    baseline: ruleFields(base.rule, base.rationale),
    before: ruleFields(values.rule, values.rationale),
    after: ruleFields(value.rule, value.rationale),
    atomicFields: RULE_ATOMIC_FIELDS,
  }
})
const matchConflict = computed(() => {
  if (!matchComparison.value) return false
  const { baseline, before, after } = matchComparison.value
  return !sameConfig(before.match, baseline.match) && !sameConfig(after.match, baseline.match) && !sameConfig(before.match, after.match)
})
const ruleLabels = computed(() => ({
  ...Object.fromEntries(RULE_FIELDS.filter(key => i18n.global.te('console.guard.ruleFields.' + key)).map(key => [
    matchComparison.value && key !== 'name' && key !== 'summary' ? 'match.' + key : key, t('console.guard.ruleFields.' + key),
  ])),
  rationale: t('console.guard.rationale'),
}))
// 正则列表可能位于 match 下，核对时保留原文，避免将表达式当成枚举值翻译。
function compareItem(path: string[], value: unknown) {
  if (typeof value === 'string' && ['allPatterns', 'anyPatterns', 'excludePatterns'].includes(path[path.length - 1]!))
    return { label: value, mono: true }
}
function apply(value: GuardCandidate) { baseline.value = clone(value); draft.value = value.rule ? clone(value.rule) : null; rationale.value = value.rationale; latest.value = null; recheck.value = null; checkedMissing.value = false }
// 首次过期已回读时复用详情或错误，重提失败和其他动作仍按原流程重新核对。
watch(blocked, value => { if (value && !latest.value && !error.value) void load(true) })
async function readCandidate(signal: AbortSignal, check: boolean) {
  if (props.id === null) return
  try {
    let value: GuardCandidate | null
    const id = baseline.value?.id ?? props.id
    if (id === 0) {
      if (!draft.value) return
      const page = await getGuardCandidates({ page: 1, pageSize: 2, ruleId: draft.value.id }, { signal, silent: true })
      if (page.total > 1) throw new Error('Ambiguous rule candidate')
      value = page.items[0] ? await getGuardCandidate(page.items[0].id, { signal, silent: true }) : null
    } else value = await getGuardCandidate(id, { signal, silent: true })
    if (signal.aborted) return
    if (check) { latest.value = value; checkedMissing.value = value === null }
    else if (value) apply(value)
    return value
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
}
async function load(check = false) {
  if (busy.value || loading.value || props.id === null) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; loading.value = true; error.value = ''
  await readCandidate(signal, check)
  if (!signal.aborted) loading.value = false
}
watch(() => props.id, id => {
  controller?.abort(); loading.value = false; busy.value = false; baseline.value = null; latest.value = null; draft.value = null; rationale.value = ''; error.value = ''; recheck.value = null; checkedMissing.value = false
  initialRule.value = null
  if (id === 0) startDraft()
  else if (id !== null) void load()
}, { immediate: true })
onScopeDispose(() => { controller?.abort(); draft.value = null; baseline.value = null })
async function canClose() { return !busy.value && (!changed.value || await confirm(t('console.guard.unsaved'))) }
async function navigate(direction: 'prev' | 'next') { if (!props.navigationLoading && await canClose()) { if (direction === 'prev') emit('prev'); else emit('next') } }
async function close() { if (await canClose()) emit('close') }
onBeforeRouteLeave(() => props.id === null || canClose())
onBeforeRouteUpdate(() => props.id === null || canClose())
function reconcile(keep: boolean) {
  if (busy.value || loading.value || !blocked.value) return
  error.value = ''
  if (latest.value) {
    // 仅编辑名称与说明时，使用最新版本即放弃草稿，本身就是确认：直接关闭并刷新列表。
    // 候选审核仍回到表单：采用最新版本后可能继续发布、驳回或翻到下一条。
    if (!keep && props.metadataOnly) { emit('saved'); emit('close'); return }
    if (keep && changed.value && draft.value) {
      if (incompatible.value) return
      const submit = saveOnKeep.value, comparison = matchComparison.value
      if (comparison) {
        applyRuleFields(mergeConfig(comparison.baseline, comparison.before, comparison.after, comparison.atomicFields))
      } else {
        const values = submit ? submittedValues(draft.value) : { rule: draft.value, rationale: rationale.value }
        const base = baseline.value?.rule ?? initialRule.value
        if (base && latest.value.rule) draft.value = mergeConfig(base, values.rule, latest.value.rule)
        rationale.value = mergeConfig(original.value.rationale, values.rationale, latest.value.rationale)
      }
      baseline.value = clone(latest.value); latest.value = null; recheck.value = null
      if (submit && changed.value) return execute('save', true)
    } else apply(latest.value)
  } else if (checkedMissing.value) recheck.value = null
}
// 名称、说明和理由可独立编辑。匹配条件、类别、权重和标志共同决定命中效果，必须整组取舍。
function ruleFields({ name, summary, ...match }: GuardRule, rationale: string) { return { name, summary, match, rationale } }
function applyRuleFields(merged: ReturnType<typeof ruleFields>) {
  draft.value = { ...merged.match, name: merged.name, summary: merged.summary }; rationale.value = merged.rationale
}
function validWeight(weight: number) { return Number.isInteger(weight) && weight >= 1 && weight <= 1000 }
function submittedValues(rule: GuardRule) {
  const current = baseline.value
  // 比较、保留与提交使用同一份有效字段；空行不应覆盖最新条件，已发布规则只写名称和说明。
  if (current?.status === 'published' && current.rule)
    return { rule: { ...current.rule, name: rule.name, summary: rule.summary }, rationale: current.rationale }
  return {
    rule: { ...rule, allPatterns: rule.allPatterns.filter(Boolean), anyPatterns: rule.anyPatterns.filter(Boolean), excludePatterns: rule.excludePatterns.filter(Boolean) },
    rationale: rationale.value,
  }
}
async function saveRule(rule: GuardRule, signal: AbortSignal, confirmed: boolean) {
  const current = baseline.value, values = submittedValues(rule)
  const mine = ruleFields(values.rule, values.rationale)
  const update = async (version: GuardCandidate | null, { name, summary, match, rationale }: typeof mine) => {
    const command = { id: version?.id ?? 0, revision: version?.revision ?? 0 }
    const options = { signal, silent: true }
    const result = version?.status === 'published'
      ? await updateGuardRuleMetadata({ ...command, name, summary }, options)
      : await saveGuardCandidate({ ...command, rule: { ...match, name, summary }, rationale }, options)
    if (!signal.aborted) apply(result)
  }
  // 新建候选和首次起草都没有可供三方比较的规则，不能重放。
  if (!current?.id || !current.rule) { await update(current, mine); return true }
  const ruleId = current.rule.id
  return updateWithMerge({
    signal, current, confirmed, draft: mine, atomicFields: RULE_ATOMIC_FIELDS,
    config: version => ruleFields(version.rule!, version.rationale),
    read: async () => {
      const value = await readCandidate(signal, true)
      // 状态转换会改变允许写入的字段和命令，即使内容相同也只能交给操作者核对。
      if (value?.id === current.id && value.status === current.status && current.status !== 'dismissed'
        && rule.id === ruleId && value.rule?.id === ruleId) return value
    },
    canMerge: merged => validWeight(merged.match.weight),
    rebase: (version, merged) => {
      baseline.value = clone(version); latest.value = null
      applyRuleFields(merged)
    },
    update,
  })
}
async function execute(action: 'save' | 'generate' | 'publish' | 'dismiss' | 'disable' | 'reopen', confirmed = false) {
  const ready = () => !busy.value && !loading.value && !blocked.value && props.id !== null
  if (!ready()) return
  if (action !== 'save' && changed.value) { error.value = t('console.guard.saveDraftFirst'); return }
  const ask = action === 'publish' ? 'console.guard.publishConfirm' : action === 'generate' ? 'console.guard.generateConfirm' : null
  // 确认期间候选可能被刷新或切换，作答后重新检查前置条件。
  if (ask && (!await confirm(t(ask)) || !ready())) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; busy.value = true; error.value = ''; checkedMissing.value = false
  try {
    if (action === 'save') {
      if (!draft.value) return
      if (!validWeight(draft.value.weight)) { error.value = t('console.guard.range', { min: 1, max: 1000 }); return }
      const saved = await saveRule(draft.value, signal, confirmed)
      if (signal.aborted) return
      if (!saved) { recheck.value = { conflict: true, save: true }; return }
      if (latest.value) apply(latest.value)
    } else {
      const id = baseline.value?.id ?? 0, revision = baseline.value?.revision ?? 0
      const result = await actOnGuardCandidate({ id, revision, action }, { signal, silent: true })
      if (!signal.aborted) apply(result)
    }
    if (!signal.aborted) { toast.push(t('console.guard.operationConfirmed'), 'success'); emit('saved') }
  } catch (cause) {
    if (!signal.aborted) {
      const status = cause instanceof ApiError ? cause.status : 0
      if (status >= 400 && status < 500 && ![408, 409].includes(status)) error.value = operationError(cause)
      else recheck.value = { conflict: status === 409, save: action === 'save' }
    }
  } finally { if (!signal.aborted) busy.value = false }
}
const metadata = computed(() => [{ label: t('console.guard.ruleFields.category'), value: draft.value?.category }, { label: t('console.guard.ruleFields.weight'), value: draft.value?.weight }, { label: t('console.guard.v567ff46bcb'), value: baseline.value ? t('console.guard.candidateSource.' + baseline.value.source) : null }, { label: t('console.guard.candidateColumns.evidence'), value: baseline.value ? baseline.value.evidenceCount + ' · ' + t('console.guard.quality.' + baseline.value.evidenceQuality) : null }])
// 复审详情分页：证据（含规则理由）/ 规则草稿；新建手工草稿（id 为 0）直接进入草稿页。
const tab = ref<'evidence' | 'draft'>('evidence')
watch(() => props.id, id => { if (id !== null) tab.value = id === 0 ? 'draft' : 'evidence' }, { immediate: true })
const tabs = computed(() => [
  { value: 'evidence' as const, label: t('console.guard.vb5e3420313') },
  { value: 'draft' as const, label: t('console.guard.v4f8770e69f') },
])
// 摘要条复用候选元数据；来源附带平台名称。
const stats = computed(() => metadata.value.map((item, i) => ({ label: item.label, value: item.value == null ? null : String(item.value) + (i === 2 && baseline.value?.protocol ? ' · ' + baseline.value.protocol : '') })))
</script>
<template>
  <UDialog v-if="metadataOnly" :open="id !== null" :title="t('console.guard.editMetadata')" size="md" @close="close">
        <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!draft && !baseline" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <ReconcilePanel v-if="blocked" :notice="resolved ? undefined : notice" :loading="loading" :error="error" @retry="load(true)">
      <template v-if="checkedMissing && !latest" #check>
        <UNotice tone="info">{{ t('console.guard.candidateNotFound') }}</UNotice>
        <div><UButton @click="reconcile(true)">{{ t('console.guard.retrySameId') }}</UButton></div>
      </template>
      <template v-if="latest">
        <p class="faint gcd__meta">{{ t('console.guard.candidateState.' + latest.status) }} · {{ t('console.reconcile.revision', { revision: latest.revision }) }}</p>
        <ConfigComparison v-model:resolved="resolved" :keep-hint="saveOnKeep" :baseline="comparisonBase" :before="mine" :after="current" :fields="['name', 'summary']" :labels="ruleLabels" caption="" />
        <UNotice v-if="incompatible" tone="warn">{{ t('console.guard.candidateStatusChanged') }}</UNotice>
      </template>
    </ReconcilePanel>

          <fieldset v-show="!blocked" :disabled="busy || loading" :inert="busy || loading">
        <UButton v-if="!draft && editable" @click="startDraft">{{ t('console.guard.manualDraft') }}</UButton>
        <SettingList v-if="draft" :bleed="false">
          <SettingRow v-for="field in (['name', 'summary'] as const)" :id="'candidate-' + field" :key="field" :label="t('console.guard.ruleFields.' + field)" :description="t('console.guard.metadataHint')"><template #below><UInput v-model="draft[field]" :disabled="status === 'dismissed'" :aria-label="t('console.guard.ruleFields.' + field)" /></template></SettingRow>
          <template v-if="!metadataOnly">
            <SettingRow v-for="field in (['id', 'category', 'pattern'] as const)" :id="'candidate-' + field" :key="field" :label="t('console.guard.ruleFields.' + field)" :description="field === 'pattern' ? t('console.guard.regexHint') : undefined"><template #below><UInput v-model="draft[field]" :disabled="!editable || (field === 'id' && !!baseline)" :aria-label="t('console.guard.ruleFields.' + field)" mono /></template></SettingRow>
            <SettingRow id="candidate-weight" :label="t('console.guard.ruleFields.weight')"><UInput :model-value="String(draft.weight)" type="number" min="1" max="1000" :disabled="!editable" :aria-label="t('console.guard.ruleFields.weight')" @update:model-value="value => draft!.weight = value.trim() ? Number(value) : NaN" /></SettingRow>
            <SettingRow v-for="flag in (['strict', 'signalOnly'] as const)" :id="'candidate-' + flag" :key="flag" :label="t('console.guard.ruleFields.' + flag)"><USwitch v-model="draft[flag]" :disabled="!editable" :label="t('console.guard.ruleFields.' + flag)" /></SettingRow>
            <SettingRow v-for="field in (['allPatterns', 'anyPatterns', 'excludePatterns'] as const)" :id="'candidate-' + field" :key="field" :label="t('console.guard.ruleFields.' + field)" :description="t('console.guard.patternListHint')"><template #below><textarea :value="draft[field].join('\n')" :disabled="!editable" rows="3" :aria-label="t('console.guard.ruleFields.' + field)" @input="draft![field] = ($event.target as HTMLTextAreaElement).value.split('\n')" /></template></SettingRow>
            <SettingRow id="candidate-rationale" :label="t('console.guard.rationale')"><template #below><textarea v-model="rationale" :disabled="!editable" rows="3" :aria-label="t('console.guard.rationale')" /></template></SettingRow>
          </template>
        </SettingList>
      </fieldset>
        <template #footer>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <UButton v-if="!blocked" :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton>
      <UButton v-if="blocked && latest && resolved" variant="primary" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else-if="blocked"><UButton :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="!latest || incompatible" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
      <template v-else>
      <UButton v-if="draft && status !== 'dismissed'" :loading="busy" :disabled="blocked || loading || !changed" @click="execute('save')">{{ t(status === 'published' ? 'console.guard.saveRuleMetadata' : 'console.guard.saveCandidate') }}</UButton>
      <template v-if="baseline && !metadataOnly">
        <UButton v-if="editable && baseline.evidenceQuality === 'complete'" :disabled="busy || blocked || changed" @click="execute('generate')">{{ t('console.guard.generate') }}</UButton>
        <UButton v-if="editable && baseline.rule" variant="primary" :disabled="busy || blocked || changed" @click="execute('publish')">{{ t('console.guard.publish') }}</UButton>
        <UButton v-if="status === 'pending'" :disabled="busy || blocked || changed" @click="execute('dismiss')">{{ t('console.guard.dismiss') }}</UButton>
        <UButton v-if="status === 'published'" :disabled="busy || blocked || changed" @click="execute('disable')">{{ t('console.guard.disableRule') }}</UButton>
        <UButton v-if="status === 'dismissed'" :disabled="busy || blocked" @click="execute('reopen')">{{ t('console.guard.reopen') }}</UButton>
      </template>
      </template>
    </template>

  </UDialog>
  <RecordDialog v-else :open="id !== null" :title="draft?.name || draft?.id || t('console.guard.reviewCandidate')" :subtitle="baseline ? '#' + baseline.id : ''" :index="index ?? 0" :total="total ?? 1" :busy="navigationLoading || busy" @close="close" @prev="navigate('prev')" @next="navigate('next')">
    <template #status><StatusText :tone="status === 'published' ? 'ok' : status === 'pending' ? 'warn' : 'neutral'">{{ t('console.guard.candidateState.' + status) }}</StatusText></template>
    <template #summary><RecordStats v-if="baseline || draft" :items="stats" /></template>
    <template #tabs><UTabs v-model="tab" :items="tabs" /></template>
    <template #main>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!draft && !baseline" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <ReconcilePanel v-if="blocked" :notice="resolved ? undefined : notice" :loading="loading" :error="error" @retry="load(true)">
      <template v-if="checkedMissing && !latest" #check>
        <UNotice tone="info">{{ t('console.guard.candidateNotFound') }}</UNotice>
        <div><UButton @click="reconcile(true)">{{ t('console.guard.retrySameId') }}</UButton></div>
      </template>
      <template v-if="latest">
        <p class="faint gcd__meta">{{ t('console.guard.candidateState.' + latest.status) }} · {{ t('console.reconcile.revision', { revision: latest.revision }) }}</p>
        <ConfigComparison v-model:resolved="resolved" :keep-hint="saveOnKeep" v-bind="matchComparison ?? { baseline: comparisonBase, before: mine, after: current, fields: RULE_FIELDS }" :labels="ruleLabels" :item="compareItem" caption="">
          <template v-if="matchConflict" #keepHint="{ conflicts }"><UNotice tone="warn">{{ t('console.guard.matchConflictHint', { count: conflicts }) }}</UNotice></template>
        </ConfigComparison>
        <UNotice v-if="incompatible" tone="warn">{{ t('console.guard.candidateStatusChanged') }}</UNotice>
      </template>
    </ReconcilePanel>
      <!-- 证据：规则理由与原始证据；草稿：可编辑的规则字段（发布、生成等操作在底部） -->
      <template v-if="tab === 'evidence'">
        <UNotice v-if="baseline && baseline.evidenceQuality !== 'complete'" tone="warn">{{ t('console.guard.evidenceHint') }}</UNotice>
        <PanelSection :title="t('console.guard.vea5a704d05')"><p class="gl__text">{{ rationale || '—' }}</p></PanelSection>
        <PanelSection :title="t('console.guard.vb5e3420313')"><pre v-if="baseline?.evidence" class="gl__pre mono">{{ baseline.evidence }}</pre><p v-else class="faint gl__hint">{{ t('console.guard.noEvidence') }}</p><p class="faint gl__hint">{{ t('console.guard.evidenceHint') }}</p></PanelSection>
      </template>
      <template v-else><fieldset v-show="!blocked" :disabled="busy || loading" :inert="busy || loading">
        <UButton v-if="!draft && editable" @click="startDraft">{{ t('console.guard.manualDraft') }}</UButton>
        <SettingList v-if="draft" :bleed="false">
          <SettingRow v-for="field in (['name', 'summary'] as const)" :id="'candidate-' + field" :key="field" :label="t('console.guard.ruleFields.' + field)" :description="t('console.guard.metadataHint')"><template #below><UInput v-model="draft[field]" :disabled="status === 'dismissed'" :aria-label="t('console.guard.ruleFields.' + field)" /></template></SettingRow>
          <template v-if="!metadataOnly">
            <SettingRow v-for="field in (['id', 'category', 'pattern'] as const)" :id="'candidate-' + field" :key="field" :label="t('console.guard.ruleFields.' + field)" :description="field === 'pattern' ? t('console.guard.regexHint') : undefined"><template #below><UInput v-model="draft[field]" :disabled="!editable || (field === 'id' && !!baseline)" :aria-label="t('console.guard.ruleFields.' + field)" mono /></template></SettingRow>
            <SettingRow id="candidate-weight" :label="t('console.guard.ruleFields.weight')"><UInput :model-value="String(draft.weight)" type="number" min="1" max="1000" :disabled="!editable" :aria-label="t('console.guard.ruleFields.weight')" @update:model-value="value => draft!.weight = value.trim() ? Number(value) : NaN" /></SettingRow>
            <SettingRow v-for="flag in (['strict', 'signalOnly'] as const)" :id="'candidate-' + flag" :key="flag" :label="t('console.guard.ruleFields.' + flag)"><USwitch v-model="draft[flag]" :disabled="!editable" :label="t('console.guard.ruleFields.' + flag)" /></SettingRow>
            <SettingRow v-for="field in (['allPatterns', 'anyPatterns', 'excludePatterns'] as const)" :id="'candidate-' + field" :key="field" :label="t('console.guard.ruleFields.' + field)" :description="t('console.guard.patternListHint')"><template #below><textarea :value="draft[field].join('\n')" :disabled="!editable" rows="3" :aria-label="t('console.guard.ruleFields.' + field)" @input="draft![field] = ($event.target as HTMLTextAreaElement).value.split('\n')" /></template></SettingRow>
            <SettingRow id="candidate-rationale" :label="t('console.guard.rationale')"><template #below><textarea v-model="rationale" :disabled="!editable" rows="3" :aria-label="t('console.guard.rationale')" /></template></SettingRow>
          </template>
        </SettingList>
      </fieldset></template>
    </template>
    <template #footer>
      <UButton :disabled="busy" @click="close">{{ t('console.close') }}</UButton>
      <UButton v-if="blocked && latest && resolved" variant="primary" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else-if="blocked"><UButton :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="!latest || incompatible" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
      <template v-else>
      <UButton v-if="draft && status !== 'dismissed'" :loading="busy" :disabled="blocked || loading || !changed" @click="execute('save')">{{ t(status === 'published' ? 'console.guard.saveRuleMetadata' : 'console.guard.saveCandidate') }}</UButton>
      <template v-if="baseline && !metadataOnly">
        <UButton v-if="editable && baseline.evidenceQuality === 'complete'" :disabled="busy || blocked || changed" @click="execute('generate')">{{ t('console.guard.generate') }}</UButton>
        <UButton v-if="editable && baseline.rule" variant="primary" :disabled="busy || blocked || changed" @click="execute('publish')">{{ t('console.guard.publish') }}</UButton>
        <UButton v-if="status === 'pending'" :disabled="busy || blocked || changed" @click="execute('dismiss')">{{ t('console.guard.dismiss') }}</UButton>
        <UButton v-if="status === 'published'" :disabled="busy || blocked || changed" @click="execute('disable')">{{ t('console.guard.disableRule') }}</UButton>
        <UButton v-if="status === 'dismissed'" :disabled="busy || blocked" @click="execute('reopen')">{{ t('console.guard.reopen') }}</UButton>
      </template>
      </template>
    </template>

  </RecordDialog>
</template>
<style scoped>
.gcd__meta { margin: 0; font-size: var(--text-xs); }
.gl__rule { display: grid; line-height: 1.4; font-size: var(--text-sm); min-width: 0; }
.gl__chip { display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 600; white-space: nowrap; background: var(--tint-bg); color: var(--tint-fg); }
.gl__chip.is-neutral { background: var(--surface-2); color: var(--text-2); }
.gl__rule .faint { font-size: var(--text-xs); }
.gl__ev { display: flex; align-items: center; gap: 8px; }
.gl__why { display: block; overflow: hidden; text-overflow: ellipsis; cursor: pointer; }
.gl__text { font-size: var(--text-sm); line-height: 1.6; }
.gl__pre { margin: 0; padding: var(--space-3); white-space: pre-wrap; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.gl__hint { margin-top: var(--space-2); font-size: var(--text-xs); }

.candidate__editor { font-size: var(--text-sm); }.candidate__editor summary { cursor: pointer; color: var(--text-2); margin-bottom: var(--space-3); } fieldset { border: 0; padding: 0; margin: 0; min-width: 0; } pre { white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-xs); max-height: 260px; overflow: auto; } textarea { width: 100%; padding: 10px; background: var(--surface); color: var(--text); border: 1px solid var(--line); font-family: var(--font-mono); }
</style>
