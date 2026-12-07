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
import { t } from '@/i18n'
const props = defineProps<{ id: number | null, metadataOnly?: boolean, index?: number, total?: number, navigationLoading?: boolean, navigationError?: string }>()
const emit = defineEmits<{ close: [], saved: [], prev: [], next: [], retryNavigation: [] }>()
const { confirm } = useConfirm()
const baseline = ref<GuardCandidate | null>(null), latest = ref<GuardCandidate | null>(null), draft = ref<GuardRule | null>(null), rationale = ref('')
const loading = ref(false), busy = ref(false), error = ref(''), blocked = ref(false), checkedMissing = ref(false)
const toast = useToast(), clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
let controller: AbortController | undefined
const blank = (): GuardRule => ({ id: 'custom_' + crypto.randomUUID(), name: '', summary: '', category: '', pattern: '', weight: 50, strict: false, signalOnly: false, allPatterns: [], anyPatterns: [], excludePatterns: [] })
const status = computed(() => baseline.value?.status ?? 'pending')
const editable = computed(() => !props.metadataOnly && ['pending', 'disabled'].includes(status.value))
const changed = computed(() => !!draft.value && (!baseline.value || JSON.stringify(draft.value) !== JSON.stringify(baseline.value.rule) || rationale.value !== baseline.value.rationale))
function apply(value: GuardCandidate) { baseline.value = clone(value); draft.value = value.rule ? clone(value.rule) : null; rationale.value = value.rationale; latest.value = null; blocked.value = false; checkedMissing.value = false }
async function load(check = false) {
  if (busy.value || loading.value || props.id === null) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; loading.value = true; error.value = ''
  try {
    let value: GuardCandidate | null
    const id = baseline.value?.id ?? props.id
    if (id === 0) {
      if (!draft.value) return
      const page = await getGuardCandidates({ page: 1, pageSize: 2, ruleId: draft.value.id }, { signal, silent: true })
      if (page.total > 1) throw new Error('Ambiguous rule candidate')
      value = page.items[0] ? await getGuardCandidate(page.items[0].id, { signal, silent: true }) : null
    } else value = await getGuardCandidate(id, { signal, silent: true })
    if (!signal.aborted) { if (check) { latest.value = value; checkedMissing.value = value === null } else if (value) apply(value) }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
watch(() => props.id, id => {
  controller?.abort(); loading.value = false; busy.value = false; baseline.value = null; latest.value = null; draft.value = null; rationale.value = ''; error.value = ''; blocked.value = false; checkedMissing.value = false
  if (id === 0) draft.value = blank()
  else if (id !== null) void load()
}, { immediate: true })
onScopeDispose(() => { controller?.abort(); draft.value = null; baseline.value = null })
async function canClose() { return !busy.value && (!changed.value || await confirm(t('console.guard.unsaved'))) }
async function navigate(direction: 'prev' | 'next') { if (!props.navigationLoading && await canClose()) { if (direction === 'prev') emit('prev'); else emit('next') } }
async function close() { if (await canClose()) emit('close') }
onBeforeRouteLeave(() => props.id === null || canClose())
onBeforeRouteUpdate(() => props.id === null || canClose())
function reconcile(keep: boolean) {
  if (latest.value) {
    if (keep) { baseline.value = clone(latest.value); latest.value = null; blocked.value = false }
    else apply(latest.value)
  } else if (checkedMissing.value) blocked.value = false
  error.value = ''
}
async function execute(action: 'save' | 'generate' | 'publish' | 'dismiss' | 'disable' | 'reopen') {
  const ready = () => !busy.value && !loading.value && !blocked.value && props.id !== null
  if (!ready()) return
  if (action !== 'save' && changed.value) { error.value = t('console.guard.saveDraftFirst'); return }
  const ask = action === 'publish' ? 'console.guard.publishConfirm' : action === 'generate' ? 'console.guard.generateConfirm' : null
  // 确认期间候选可能被刷新或切换，作答后重新检查前置条件。
  if (ask && (!await confirm(t(ask)) || !ready())) return
  const id = baseline.value?.id ?? 0, revision = baseline.value?.revision ?? 0
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; busy.value = true; error.value = ''
  try {
    const options = { signal, silent: true }
    let result: GuardCandidate
    if (action === 'save') {
      if (!draft.value) return
      if (!Number.isInteger(draft.value.weight) || draft.value.weight < 1 || draft.value.weight > 1000) { error.value = t('console.guard.range', { min: 1, max: 1000 }); return }
      result = status.value === 'published'
        ? await updateGuardRuleMetadata({ id, revision, name: draft.value.name, summary: draft.value.summary }, options)
        : await saveGuardCandidate({ id, revision, rule: { ...clone(draft.value), allPatterns: draft.value.allPatterns.filter(Boolean), anyPatterns: draft.value.anyPatterns.filter(Boolean), excludePatterns: draft.value.excludePatterns.filter(Boolean) }, rationale: rationale.value }, options)
    } else result = await actOnGuardCandidate({ id, revision, action }, options)
    if (!signal.aborted) { apply(result); toast.push(t('console.guard.operationConfirmed'), 'success'); emit('saved') }
  } catch (cause) {
    if (!signal.aborted) { error.value = operationError(cause); blocked.value = !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status)) }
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
        <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!draft && !baseline" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <div v-if="blocked"><UNotice tone="warn">{{ t('console.guard.recheckOperation') }}</UNotice><UButton :loading="loading" @click="load(true)">{{ t('console.group.checkLatest') }}</UButton>
      <template v-if="latest"><p>{{ t('console.guard.candidateState.' + latest.status) }} · {{ latest.revision }}</p><pre>{{ JSON.stringify(latest.rule, null, 2) }}</pre><UButton @click="reconcile(false)">{{ t('console.group.useLatest') }}</UButton><UButton @click="reconcile(true)">{{ t('console.group.keepDraft') }}</UButton></template>
      <template v-else-if="checkedMissing"><UNotice tone="info">{{ t('console.guard.candidateNotFound') }}</UNotice><UButton @click="reconcile(true)">{{ t('console.guard.retrySameId') }}</UButton></template>
    </div>

          <fieldset :disabled="busy || loading">
        <UButton v-if="!draft && editable" @click="draft = blank()">{{ t('console.guard.manualDraft') }}</UButton>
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
      <UButton :disabled="busy" @click="close">{{ t('console.close') }}</UButton>
      <UButton v-if="draft && status !== 'dismissed'" :loading="busy" :disabled="blocked || loading || !changed" @click="execute('save')">{{ t(status === 'published' ? 'console.guard.saveRuleMetadata' : 'console.guard.saveCandidate') }}</UButton>
      <template v-if="baseline && !metadataOnly">
        <UButton v-if="editable && baseline.evidenceQuality === 'complete'" :disabled="busy || blocked || changed" @click="execute('generate')">{{ t('console.guard.generate') }}</UButton>
        <UButton v-if="editable && baseline.rule" variant="primary" :disabled="busy || blocked || changed" @click="execute('publish')">{{ t('console.guard.publish') }}</UButton>
        <UButton v-if="status === 'pending'" :disabled="busy || blocked || changed" @click="execute('dismiss')">{{ t('console.guard.dismiss') }}</UButton>
        <UButton v-if="status === 'published'" :disabled="busy || blocked || changed" @click="execute('disable')">{{ t('console.guard.disableRule') }}</UButton>
        <UButton v-if="status === 'dismissed'" :disabled="busy || blocked" @click="execute('reopen')">{{ t('console.guard.reopen') }}</UButton>
      </template>
    </template>

  </UDialog>
  <RecordDialog v-else :open="id !== null" :title="draft?.name || draft?.id || t('console.guard.reviewCandidate')" :subtitle="baseline ? '#' + baseline.id : ''" :index="index ?? 0" :total="total ?? 1" :busy="navigationLoading || busy" @close="close" @prev="navigate('prev')" @next="navigate('next')">
    <template #status><StatusText :tone="status === 'published' ? 'ok' : status === 'pending' ? 'warn' : 'neutral'">{{ t('console.guard.candidateState.' + status) }}</StatusText></template>
    <template #summary><RecordStats v-if="baseline || draft" :items="stats" /></template>
    <template #tabs><UTabs v-model="tab" :items="tabs" /></template>
    <template #main>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!draft && !baseline" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <div v-if="blocked"><UNotice tone="warn">{{ t('console.guard.recheckOperation') }}</UNotice><UButton :loading="loading" @click="load(true)">{{ t('console.group.checkLatest') }}</UButton>
      <template v-if="latest"><p>{{ t('console.guard.candidateState.' + latest.status) }} · {{ latest.revision }}</p><pre>{{ JSON.stringify(latest.rule, null, 2) }}</pre><UButton @click="reconcile(false)">{{ t('console.group.useLatest') }}</UButton><UButton @click="reconcile(true)">{{ t('console.group.keepDraft') }}</UButton></template>
      <template v-else-if="checkedMissing"><UNotice tone="info">{{ t('console.guard.candidateNotFound') }}</UNotice><UButton @click="reconcile(true)">{{ t('console.guard.retrySameId') }}</UButton></template>
    </div>
      <!-- 证据：规则理由与原始证据；草稿：可编辑的规则字段（发布、生成等操作在底部） -->
      <template v-if="tab === 'evidence'">
        <UNotice v-if="baseline && baseline.evidenceQuality !== 'complete'" tone="warn">{{ t('console.guard.evidenceHint') }}</UNotice>
        <PanelSection :title="t('console.guard.vea5a704d05')"><p class="gl__text">{{ rationale || '—' }}</p></PanelSection>
        <PanelSection :title="t('console.guard.vb5e3420313')"><pre v-if="baseline?.evidence" class="gl__pre mono">{{ baseline.evidence }}</pre><p v-else class="faint gl__hint">{{ t('console.guard.noEvidence') }}</p><p class="faint gl__hint">{{ t('console.guard.evidenceHint') }}</p></PanelSection>
      </template>
      <template v-else><fieldset :disabled="busy || loading">
        <UButton v-if="!draft && editable" @click="draft = blank()">{{ t('console.guard.manualDraft') }}</UButton>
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
      <UButton v-if="draft && status !== 'dismissed'" :loading="busy" :disabled="blocked || loading || !changed" @click="execute('save')">{{ t(status === 'published' ? 'console.guard.saveRuleMetadata' : 'console.guard.saveCandidate') }}</UButton>
      <template v-if="baseline && !metadataOnly">
        <UButton v-if="editable && baseline.evidenceQuality === 'complete'" :disabled="busy || blocked || changed" @click="execute('generate')">{{ t('console.guard.generate') }}</UButton>
        <UButton v-if="editable && baseline.rule" variant="primary" :disabled="busy || blocked || changed" @click="execute('publish')">{{ t('console.guard.publish') }}</UButton>
        <UButton v-if="status === 'pending'" :disabled="busy || blocked || changed" @click="execute('dismiss')">{{ t('console.guard.dismiss') }}</UButton>
        <UButton v-if="status === 'published'" :disabled="busy || blocked || changed" @click="execute('disable')">{{ t('console.guard.disableRule') }}</UButton>
        <UButton v-if="status === 'dismissed'" :disabled="busy || blocked" @click="execute('reopen')">{{ t('console.guard.reopen') }}</UButton>
      </template>
    </template>

  </RecordDialog>
</template>
<style scoped>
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
