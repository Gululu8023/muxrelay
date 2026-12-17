<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USwitch, UToggleRow } from '@/ui'
import RecordDialog from '@/patterns/RecordDialog.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import SettingList from '@/patterns/SettingList.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import { actOnGuardCandidate, getGuardCandidate, getGuardCandidates, saveGuardCandidate, updateGuardRuleMetadata } from '@/api/modules/guard'
import type { GuardCandidate, GuardCandidateAction, GuardRule } from '@/api/modules/guard'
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
// 翻条先切换请求目标，记录、表单和序号仍属于同一份成功详情。列表或详情失败时只允许重试、关闭。
const differentRecord = computed(() => props.id !== null && props.id !== 0 && props.id !== baseline.value?.id)
const navigating = computed(() => !!props.navigationLoading || !!props.navigationError || differentRecord.value)
const locked = computed(() => busy.value || loading.value || navigating.value)
const displayed = ref<{ index: number, total: number }>()
watch(() => [props.id, props.index, props.total, navigating.value], () => {
  if (props.id === null) displayed.value = undefined
  else if (!navigating.value) displayed.value = { index: props.index ?? 0, total: props.total ?? 1 }
}, { immediate: true })
const recheck = ref<{ conflict: boolean, save: boolean } | null>(null)
const blocked = computed(() => !!recheck.value)
const notice = computed(() => t(recheck.value?.conflict ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice'))
// 对比表回传：已没有待取舍的差异时，底栏只给一个完成按钮（与使用最新版本同一处理）
const resolved = ref(false)
const toast = useToast(), clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
let controller: AbortController | undefined
const blank = (): GuardRule => ({ id: 'custom_' + crypto.randomUUID(), name: '', summary: '', category: '', pattern: '', weight: 50, strict: false, signalOnly: false, allPatterns: [], anyPatterns: [], excludePatterns: [] })
// 首次手工起草也有初值，冲突时未改过的默认值不能覆盖他人刚保存的规则。
const initialRule = ref<GuardRule | null>(null)
function startDraft() { initialRule.value = blank(); draft.value = clone(initialRule.value); extraOpen.value = false }
// 附加条件的折叠状态只在载入或新建时按已有内容决定，编辑过程中不随内容自动收起。
const extraOpen = ref(false)
const hasExtra = (rule: GuardRule | null | undefined) => !!rule && [rule.allPatterns, rule.anyPatterns, rule.excludePatterns].some(list => list.some(Boolean))
const status = computed(() => baseline.value?.status ?? 'pending')
const editable = computed(() => !props.metadataOnly && ['pending', 'disabled'].includes(status.value))
const changed = computed(() => !!draft.value && (!baseline.value || !sameConfig(draft.value, baseline.value.rule) || rationale.value !== baseline.value.rationale))
const RULE_FIELDS = ['name', 'summary', 'id', 'pattern', 'category', 'weight', 'strict', 'signalOnly', 'allPatterns', 'anyPatterns', 'excludePatterns', 'rationale'] as const
const RULE_ATOMIC_FIELDS = ['match'] as const
const original = computed(() => ({ ...(baseline.value?.rule ?? initialRule.value), rationale: baseline.value?.rationale ?? '' }))
// 发布等操作须核对候选状态，字段一致不能证明操作已生效。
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
function apply(value: GuardCandidate) { if (value.id !== baseline.value?.id) extraOpen.value = hasExtra(value.rule); baseline.value = clone(value); draft.value = value.rule ? clone(value.rule) : null; rationale.value = value.rationale; latest.value = null; recheck.value = null; checkedMissing.value = false }
// 首次过期已回读时复用详情或错误，重提失败和其他动作仍按原流程重新核对。
watch(blocked, value => { if (value && !latest.value && !error.value) void load(true) })
async function readCandidate(signal: AbortSignal, check: boolean) {
  if (props.id === null) return
  try {
    let value: GuardCandidate | null
    // 核对读取当前草稿的基线（含首次保存后取得的 ID），翻条则必须读取目标 ID。
    const id = check ? baseline.value?.id ?? props.id : props.id
    if (id === 0) {
      if (!draft.value) return
      const page = await getGuardCandidates({ page: 1, pageSize: 2, ruleId: draft.value.id }, { signal, silent: true })
      if (page.total > 1) throw new Error('Ambiguous rule candidate')
      value = page.items[0] ? await getGuardCandidate(page.items[0].id, { signal, silent: true }) : null
    } else value = await getGuardCandidate(id, { signal, silent: true })
    if (signal.aborted) return
    if (check) { latest.value = value; checkedMissing.value = value === null }
    else if (value) { initialRule.value = null; apply(value) }
    return value
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
}
async function load(check = false) {
  if (busy.value || loading.value || props.id === null || (check && navigating.value)) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; loading.value = true; error.value = ''
  await readCandidate(signal, check)
  if (!signal.aborted) loading.value = false
}
watch(() => props.id, id => {
  controller?.abort(); loading.value = false; busy.value = false; error.value = ''
  if (id !== null && id !== 0 && !props.metadataOnly) { void load(); return }
  baseline.value = null; latest.value = null; draft.value = null; rationale.value = ''; recheck.value = null; checkedMissing.value = false
  initialRule.value = null
  if (id === 0) startDraft()
  else if (id !== null) void load()
}, { immediate: true })
onScopeDispose(() => { controller?.abort(); draft.value = null; baseline.value = null })
async function canClose() { return !busy.value && (!changed.value || await confirm(t('console.guard.unsaved'))) }
async function navigate(direction: 'prev' | 'next') {
  const id = props.id
  if (locked.value || !await canClose() || locked.value || props.id !== id) return
  if (direction === 'prev') emit('prev')
  else emit('next')
}
async function close() { if (await canClose()) emit('close') }
onBeforeRouteLeave(() => props.id === null || canClose())
onBeforeRouteUpdate(() => props.id === null || canClose())
function reconcile(keep: boolean) {
  if (locked.value || !blocked.value) return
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
async function execute(action: 'save' | GuardCandidateAction, confirmed = false) {
  const current = baseline.value
  const ready = () => !locked.value && !blocked.value && props.id !== null && baseline.value === current
  if (!ready()) return
  if (action !== 'save' && changed.value) { error.value = t('console.guard.saveDraftFirst'); return }
  // 确认期间候选可能被刷新或切换，作答后重新检查前置条件。
  if (action === 'publish' && (!await confirm(t('console.guard.publishConfirm')) || !ready())) return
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
// 类别与权重在表单里可编辑，标题下只放不可编辑的来源与样本事实，避免与草稿重复。
const subtitle = computed(() => {
  const value = baseline.value
  if (!value) return ''
  // 手工规则没有来源协议和样本，出现次数与证据质量没有意义。
  if (value.source === 'manual') return ['#' + value.id, t('console.guard.candidateSource.manual')].join(' · ')
  return ['#' + value.id, t('console.guard.candidateSource.' + value.source), value.protocol, t('console.guard.candidateColumns.evidence') + ' ' + value.evidenceCount, t('console.guard.quality.' + value.evidenceQuality)].filter(Boolean).join(' · ')
})
const hasEvidence = computed(() => !!baseline.value?.evidence)
const canPublish = computed(() => !!baseline.value?.rule && !props.metadataOnly && editable.value)
// 没有样本时说明原因：手工规则本来就没有样本，其余按证据质量说明为何不可用。
const noSampleText = computed(() => {
  const value = baseline.value
  if (!value || value.source === 'manual') return t('console.guard.noSampleManual')
  return t('console.guard.noEvidence') + ' · ' + t('console.guard.quality.' + value.evidenceQuality)
})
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
        <UButton v-if="editable && baseline.rule" variant="primary" :disabled="busy || blocked || changed" @click="execute('publish')">{{ t('console.guard.publish') }}</UButton>
        <UButton v-if="status === 'pending'" :disabled="busy || blocked || changed" @click="execute('dismiss')">{{ t('console.guard.dismiss') }}</UButton>
        <UButton v-if="status === 'published'" :disabled="busy || blocked || changed" @click="execute('disable')">{{ t('console.guard.disableRule') }}</UButton>
        <UButton v-if="status === 'dismissed'" :disabled="busy || blocked" @click="execute('reopen')">{{ t('console.guard.reopen') }}</UButton>
      </template>
      </template>
    </template>

  </UDialog>
  <RecordDialog v-else :open="id !== null" :title="draft?.name || draft?.id || t('console.guard.reviewCandidate')" :subtitle="subtitle" :record-key="baseline?.id" :index="displayed?.index ?? index ?? 0" :total="displayed?.total ?? total ?? 1" :busy="locked" @close="close" @prev="navigate('prev')" @next="navigate('next')">
    <template #status><StatusText :tone="status === 'published' ? 'ok' : status === 'pending' ? 'warn' : 'neutral'">{{ t('console.guard.candidateState.' + status) }}</StatusText></template>
    <template #navigationError>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-else-if="differentRecord && error" tone="danger">{{ error }} <UButton @click="load()">{{ t('console.retry') }}</UButton></UNotice>
    </template>
    <template #main>
      <UNotice v-if="error && !blocked && !differentRecord" tone="danger">{{ error }}</UNotice>
    <ReconcilePanel v-if="blocked" :inert="navigating" :notice="resolved ? undefined : notice" :loading="loading && !differentRecord" :error="differentRecord ? '' : error" @retry="load(true)">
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
      <!-- 所有候选同一结构：左栏是依据（样本或没有样本的原因，以及规则理由），右栏是规则或尚未起草的说明，对着样本写正则不再切换标签。 -->
      <fieldset v-if="draft || baseline" v-show="!blocked" :key="baseline?.id" class="gcd" :disabled="locked" :inert="locked">
        <aside class="gcd__evidence">
          <section class="gcd__sample">
            <h4>{{ t('console.guard.vb5e3420313') }}</h4>
            <template v-if="hasEvidence">
              <pre class="gl__pre mono">{{ baseline!.evidence }}</pre>
              <p class="faint gl__hint">{{ t('console.guard.evidenceHint') }}</p>
            </template>
            <p v-else class="gcd__empty">{{ noSampleText }}</p>
          </section>
          <!-- 理由随规则草稿保存；纯证据候选起草前不能产生无法保存的编辑。 -->
          <UField :label="t('console.guard.rationale')"><textarea v-model="rationale" :disabled="!editable || !draft" rows="5" :aria-label="t('console.guard.rationale')" /></UField>
        </aside>
        <div class="gcd__form">
          <p v-if="!draft" class="gcd__blank faint">{{ t(editable ? 'console.guard.noDraftHint' : 'console.guard.evidenceOnly') }}</p>
          <template v-else>
            <UFormSection :title="t('console.guard.candidateSections.basic')">
              <UFormGrid>
                <UField :label="t('console.guard.ruleFields.name')" :hint="t('console.guard.metadataHint')"><UInput v-model="draft.name" :disabled="status === 'dismissed'" :aria-label="t('console.guard.ruleFields.name')" /></UField>
                <UField :label="t('console.guard.ruleFields.id')"><UInput v-model="draft.id" :disabled="!editable || !!baseline" :aria-label="t('console.guard.ruleFields.id')" mono /></UField>
                <UField :label="t('console.guard.ruleFields.summary')" :hint="t('console.guard.metadataHint')" span><UInput v-model="draft.summary" :disabled="status === 'dismissed'" :aria-label="t('console.guard.ruleFields.summary')" /></UField>
              </UFormGrid>
            </UFormSection>
            <UFormSection :title="t('console.guard.candidateSections.match')">
              <UField :label="t('console.guard.ruleFields.pattern')" :hint="t('console.guard.regexHint')"><UInput v-model="draft.pattern" :disabled="!editable" :aria-label="t('console.guard.ruleFields.pattern')" mono /></UField>
              <!-- 附加条件多数为空，默认折叠；载入时已有内容则展开，编辑中清空也不自动收起。 -->
              <details class="gcd__extra" :open="extraOpen" @toggle="extraOpen = ($event.target as HTMLDetailsElement).open">
                <summary>{{ t('console.guard.candidateSections.extra') }}</summary>
                <UFormGrid :columns="1">
                  <UField v-for="field in (['allPatterns', 'anyPatterns', 'excludePatterns'] as const)" :key="field" :label="t('console.guard.ruleFields.' + field)" :hint="t('console.guard.patternListHint')"><textarea :value="draft[field].join('\n')" :disabled="!editable" rows="2" :aria-label="t('console.guard.ruleFields.' + field)" @input="draft![field] = ($event.target as HTMLTextAreaElement).value.split('\n')" /></UField>
                </UFormGrid>
              </details>
            </UFormSection>
            <!-- 风险评分按类别累计，类别与权重共同决定命中后的计分，因此放在判定分组。 -->
            <UFormSection :title="t('console.guard.candidateSections.decision')">
              <UFormGrid>
                <UField :label="t('console.guard.ruleFields.category')"><UInput v-model="draft.category" :disabled="!editable" :aria-label="t('console.guard.ruleFields.category')" mono /></UField>
                <UField :label="t('console.guard.ruleFields.weight')"><UInput :model-value="String(draft.weight)" type="number" min="1" max="1000" :disabled="!editable" :aria-label="t('console.guard.ruleFields.weight')" @update:model-value="value => draft!.weight = value.trim() ? Number(value) : NaN" /></UField>
              </UFormGrid>
              <div>
                <UToggleRow v-for="flag in (['strict', 'signalOnly'] as const)" :key="flag" v-model="draft[flag]" :label="t('console.guard.ruleFields.' + flag)" :description="t('console.guard.ruleFlagHints.' + flag)" :disabled="!editable" />
              </div>
            </UFormSection>
          </template>
        </div>
      </fieldset>
    </template>
    <template #footer>
      <span v-if="changed && !blocked" class="gcd__state faint">{{ t('console.guard.v2fb2610a09') }}</span>
      <UButton :disabled="busy" @click="close">{{ t('console.close') }}</UButton>
      <UButton v-if="blocked && latest && resolved" variant="primary" :disabled="locked" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else-if="blocked"><UButton :disabled="locked || !latest" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="locked || !latest || incompatible" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
      <template v-else>
      <!-- 状态动作在前，保存草稿其次，发布作为主操作放在最右。 -->
      <template v-if="baseline && !metadataOnly">
        <UButton v-if="status === 'pending'" :disabled="locked || changed" @click="execute('dismiss')">{{ t('console.guard.dismiss') }}</UButton>
        <UButton v-if="status === 'published'" :disabled="locked || changed" @click="execute('disable')">{{ t('console.guard.disableRule') }}</UButton>
        <UButton v-if="status === 'dismissed'" :disabled="locked" @click="execute('reopen')">{{ t('console.guard.reopen') }}</UButton>
      </template>
      <!-- 尚未起草时起草规则是主操作；还不能发布（新建或未保存过规则）时保存草稿是主操作。 -->
      <UButton v-if="!draft && editable" variant="primary" :disabled="locked" @click="startDraft">{{ t('console.guard.draftRule') }}</UButton>
      <UButton v-if="draft && status !== 'dismissed'" :variant="canPublish ? 'secondary' : 'primary'" :loading="busy" :disabled="locked || !changed" @click="execute('save')">{{ t(status === 'published' ? 'console.guard.saveRuleMetadata' : 'console.guard.saveCandidate') }}</UButton>
      <UButton v-if="canPublish" variant="primary" :disabled="locked || changed" @click="execute('publish')">{{ t('console.guard.publish') }}</UButton>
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
/* 有样本时左右两栏：左栏随正文滚动时吸顶，写规则时样本始终可见；窄容器上下排列 */
.gcd { display: grid; gap: var(--space-5); align-items: start; }
.gcd { grid-template-columns: minmax(0, 5fr) minmax(0, 7fr); }
.gcd__empty { margin: 0; padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); color: var(--text-2); font-size: var(--text-sm); }
.gcd__blank { margin: 0; padding: var(--space-6) 0; text-align: center; font-size: var(--text-sm); }
.gcd__evidence { position: sticky; top: 0; display: grid; gap: var(--space-4); min-width: 0; }
.gcd__sample h4 { margin: 0 0 var(--space-2); font-size: var(--fs-section); font-weight: var(--fw-title); }
.gcd__sample pre { max-height: 320px; }
.gcd__form { display: grid; gap: var(--space-5); align-content: start; min-width: 0; }
.gcd__extra { display: grid; gap: var(--space-3); }
.gcd__extra summary { cursor: pointer; color: var(--text-2); font-size: var(--text-sm); font-weight: 550; }
.gcd__extra[open] summary { margin-bottom: var(--space-3); }
.gcd__state { margin-right: auto; font-size: var(--text-sm); }
@container (max-width: 720px) { .gcd { grid-template-columns: 1fr; } .gcd__evidence { position: static; } }
.gl__pre { margin: 0; padding: var(--space-3); white-space: pre-wrap; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
.gl__hint { margin-top: var(--space-2); font-size: var(--text-xs); }

.candidate__editor { font-size: var(--text-sm); }.candidate__editor summary { cursor: pointer; color: var(--text-2); margin-bottom: var(--space-3); } fieldset { border: 0; padding: 0; margin: 0; min-width: 0; } pre { white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-xs); max-height: 260px; overflow: auto; } textarea { width: 100%; padding: 10px; background: var(--surface); color: var(--text); border: 1px solid var(--line); font-family: var(--font-mono); }
</style>
