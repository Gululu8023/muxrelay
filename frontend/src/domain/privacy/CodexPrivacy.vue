<script setup lang="ts">
import { computed, ref, watch, onMounted, onScopeDispose } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { ArrowUp, ArrowDown, Copy, Pencil, Play, Plus, Search, Trash2 } from '@lucide/vue'
import { ACTION_TONE, UBadge, UButton, UDialog, UEmpty, UField, UIconButton, UInput, UNotice, UPagination, USelect, USwitch, UTable } from '@/ui'
import type { TableColumn } from '@/ui'
import { getPrivacySettings, savePrivacySettings, previewPrivacyPolicy } from '@/api/modules/privacy'
import type { CodexPrivacyPolicy, PrivacyRule, PrivacySettings, PrivacyPreviewResult, PrivacySample, PrivacyStep } from '@/api/modules/privacy'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { useToast } from '@/composables/useToast'
import { t } from '@/i18n'
import { usePageState, useSavedSnapshot } from '@/composables/usePageCache'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import PrivacyStatusBar from './PrivacyStatusBar.vue'
import ExpandSection from '@/patterns/ExpandSection.vue'
import RuleEditorDialog from './RuleEditorDialog.vue'
import { presets, createPreset } from './presets'
import BulkBar from '@/patterns/BulkBar.vue'
import BatchSummary from '@/patterns/BatchSummary.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import ConfigPublicationStatus from '@/domain/shared/ConfigPublicationStatus.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ReconcileCard from '@/patterns/ReconcileCard.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergePolicy, mergePolicyForSave } from './mergePolicy'
import { sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
const props = withDefaults(defineProps<{ active?: boolean }>(), { active: true })
const baseline = useSavedSnapshot<PrivacySettings>('privacy.saved')
const toast = useToast(), draft = ref<CodexPrivacyPolicy | null>(baseline.value ? JSON.parse(JSON.stringify(baseline.value.policy)) : null), latest = ref<PrivacySettings | null>(null)
const loading = ref(false), saving = ref(false), error = ref(''), blocked = ref(false), issue = ref<'conflict' | 'unknown'>('conflict'), editor = ref(false), rule = ref<PrivacyRule | null>(null)
const trying = ref(false), previewing = ref(false), sample = ref(''), preview = ref<PrivacyPreviewResult | null>(null), previewError = ref('')
let controller = new AbortController(), previewController = new AbortController()
const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
const changed = computed(() => !!draft.value && !!baseline.value && JSON.stringify(draft.value) !== JSON.stringify(baseline.value.policy))
const search = usePageState('privacy.search', ''), status = usePageState('privacy.status', 'all'), page = usePageState('privacy.page', 1), pageSize = usePageState('privacy.size', 20), selected = ref(new Set<string>())
const filtering = computed(() => search.value.trim() !== '' || status.value !== 'all')
watch([search, status, pageSize], () => { page.value = 1; selected.value.clear() }, { flush: 'sync' })
// 草稿最多 32 步；筛选无需把整份规则和替换值发送回服务端。
const filteredRules = computed(() => (draft.value?.rules ?? []).filter(rule => rule.name.toLowerCase().includes(search.value.trim().toLowerCase()) && (status.value === 'all' || rule.enabled === (status.value === 'on'))))
watch(() => filteredRules.value.length, total => { page.value = Math.min(page.value, Math.max(1, Math.ceil(total / pageSize.value))) })
const visibleRules = computed(() => filteredRules.value.slice((page.value - 1) * pageSize.value, page.value * pageSize.value))
const allSelected = computed(() => visibleRules.value.length > 0 && visibleRules.value.every(rule => selected.value.has(rule.id)))
const someSelected = computed(() => visibleRules.value.some(rule => selected.value.has(rule.id)))
function toggle(id: string) { if (!selected.value.delete(id)) selected.value.add(id) }
function toggleAll() { const remove = allSelected.value; for (const rule of visibleRules.value) { if (remove) selected.value.delete(rule.id); else selected.value.add(rule.id) } }
function bulk(enabled: boolean | null) {
  if (!draft.value || saving.value) return
  if (enabled === null) draft.value.rules = draft.value.rules.filter(rule => !selected.value.has(rule.id))
  else for (const rule of draft.value.rules) if (selected.value.has(rule.id)) rule.enabled = enabled
  selected.value.clear()
}
function addPreset(key: string) {
  if (!key || saving.value || !draft.value) return
  const value = createPreset(key)
  if (totalSteps.value + value.steps.length > 32) { error.value = t('console.privacy.stepsInvalid'); return }
  draft.value.rules.push(value)
}
const countSteps = (policy: CodexPrivacyPolicy) => policy.rules.reduce((sum, rule) => sum + rule.steps.length, 0)
const totalSteps = computed(() => draft.value ? countSteps(draft.value) : 0)
const columns = computed<TableColumn[]>(() => [{ key: 'order', label: t('console.privacy.order'), width: '64px' }, { key: 'name', label: t('console.privacy.rules'), width: '28%' }, { key: 'steps', label: t('console.privacy.overviewSteps') }, { key: 'enabled', label: t('console.privacy.tableEnabled'), width: '80px', kind: 'tag' }, { key: 'actions', label: '', width: '188px', kind: 'actions' }])
function apply(value: PrivacySettings, policy = value.policy) { selected.value.clear(); baseline.value = clone(value); draft.value = clone(policy); blocked.value = false; latest.value = null }
async function read(signal: AbortSignal) {
  try { return await getPrivacySettings({ signal, silent: true }) }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
}
async function load(check = false) {
  if (loading.value || saving.value) return
  const signal = controller.signal; loading.value = true; error.value = ''
  const result = await read(signal)
  if (signal.aborted) return
  loading.value = false
  if (!result) return
  if (check || changed.value || editor.value) {
    if (check || result.revision !== baseline.value?.revision) { if (!blocked.value) issue.value = 'conflict'; latest.value = result; blocked.value = true }
  } else apply(result)
}
onMounted(() => { if (props.active) void load() })
watch(() => props.active, active => { if (active) void load() })
onScopeDispose(() => { controller.abort(); previewController.abort(); sample.value = ''; preview.value = null })
// 分区切换也先确认草稿；后台重读只能更新基线或待核对版本，不能覆盖编辑内容。
const { confirm } = useConfirm()
async function confirmLeave() { return !saving.value && ((!changed.value && !editor.value) || await confirm(t('console.privacy.unsaved'))) }
onBeforeRouteLeave(confirmLeave)
onBeforeRouteUpdate(to => to.query.tab !== 'claude' || confirmLeave())
async function save(confirmed = false) {
  // 缓存恢复后可继续编辑，但读取与保存必须互斥，防止旧查询覆盖刚保存的配置；超出步骤上限时服务端会拒绝，先删减。
  if (controller.signal.aborted || !props.active || !draft.value || !baseline.value || loading.value || saving.value || blocked.value || editor.value || overSteps.value || !changed.value) return
  const signal = controller.signal, current = baseline.value, submitted = clone(draft.value)
  saving.value = true; error.value = ''
  try {
    const saved = await updateWithMerge({
      signal, confirmed, current, draft: submitted, config: version => version.policy,
      read: async () => {
        const version = await read(signal)
        if (version && !signal.aborted) latest.value = version
        return version
      },
      merge: mergePolicyForSave,
      // 仅重提本次点击保存的草稿。每条规则至少一步，合计 32 步也限制了最多 32 条规则。
      canMerge: policy => props.active && !editor.value && baseline.value?.revision === current.revision
        && sameConfig(draft.value, submitted) && policy.rules.every(rule => rule.steps.length > 0) && countSteps(policy) <= MAX_STEPS,
      rebase: apply,
      update: async ({ revision }, policy) => {
        const result = await savePrivacySettings({ revision, policy }, { signal, silent: true })
        if (!signal.aborted) apply(result)
      },
    })
    if (signal.aborted) return
    if (!saved) { issue.value = 'conflict'; blocked.value = true; return }
    if (latest.value) apply(latest.value)
    toast.push(t('console.saved'), 'success')
  } catch (cause) {
    if (signal.aborted) return
    if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status)) { error.value = operationError(cause); return }
    issue.value = cause instanceof ApiError && cause.status === 409 ? 'conflict' : 'unknown'
    blocked.value = true
  } finally { if (!signal.aborted) saving.value = false }
}
// 首次版本过期已回读过，读取失败时保留错误供手动重读；其他冲突与结果未知只读不重提。
watch(blocked, value => { if (value && !latest.value && !error.value) void load(true) })
// 保留本次修改按「原始版本 / 草稿 / 最新版本」三方合并，冲突的规则、全局设置与顺序都以本次修改为准。
const merge = computed(() => latest.value && baseline.value && draft.value ? mergePolicy(baseline.value.policy, draft.value, latest.value.policy) : null)
const candidates = computed(() => merge.value ? merge.value.resolve(Object.fromEntries(merge.value.conflicts.map(item => [item.id, 'mine' as const]))) : null)
const merged = computed(() => candidates.value?.mine ?? null)
const mergedSame = computed(() => !!merged.value && !!latest.value && sameConfig(merged.value, latest.value.policy))
async function reconcile(keep: boolean) {
  if (controller.signal.aborted || !props.active || !latest.value || loading.value || saving.value || editor.value) return
  // 内容一致时直接采用最新快照，避免 JSON 的键顺序差异被 changed 判作未保存。
  if (!keep || mergedSame.value) { apply(latest.value); error.value = ''; return }
  if (!merged.value) return
  // 先保留确认过的版本和合并草稿，超限时可继续删减，再次冲突时重新核对。
  apply(latest.value, merged.value); error.value = ''
  await save(true)
}
// 对比保留原始步骤数组，仅在显示时转义各字段，避免空串、换行或分隔符掩盖差异。
function stepText(step: PrivacyStep, index: number) {
  const title = [t('console.privacy.vc0f4f911c7', { value0: index + 1 }), t('console.privacy.scopeLabel.' + step.scope), t('console.privacy.action.' + step.action)]
  const fields = (['selector', 'pattern', 'replacement', 'value'] as const).map(key => {
    if (key === 'pattern' && step.action === 'remove_field')
      return step.pattern === null ? t('console.privacy.merge.unconditional') : t('console.privacy.conditional') + ' ' + JSON.stringify(step.pattern)
    return t('console.privacy.' + key) + ' ' + JSON.stringify(step[key])
  })
  const flags = (['replaceAll', 'caseInsensitive', 'multiLine'] as const).map(key => t('console.privacy.' + key) + ' ' + t(step[key] ? 'console.audit.yes' : 'console.audit.no'))
  return [title.join(' · '), ...fields, flags.join(' · ')].join('\n')
}
const ruleText = (rule: PrivacyRule) => [JSON.stringify(rule.name) + ' · ' + t(rule.enabled ? 'console.enabled' : 'console.disabled'), ...rule.steps.map(stepText)].join('\n\n')
// 全局开关或顺序与规则内容组合后可能需要确认，即使没有同一字段冲突也要核对完整三方差异。
const conflictView = computed(() => {
  if (!baseline.value || !draft.value || !latest.value || !merged.value) return null
  const original = baseline.value.policy, remote = latest.value.policy, local = draft.value
  const labels: Record<string, string> = { enabled: t('console.privacy.enabled'), onError: t('console.privacy.onError'), order: t('console.privacy.merge.order') }
  const rules = [...original.rules, ...remote.rules, ...local.rules]
  const name = (rule: PrivacyRule) => rules.some(other => other.id !== rule.id && other.name === rule.name) ? rule.name + ' (' + rule.id + ')' : rule.name
  function view(policy: CodexPrivacyPolicy) {
    const fields: Record<string, unknown> = { enabled: policy.enabled, onError: policy.onError }
    for (const rule of policy.rules) {
      // 前缀隔离规则 ID 和全局字段；单元素数组让比较组件按整条原始规则取舍，显示时才格式化。
      const key = 'rule:' + rule.id
      fields[key] = [rule]
      labels[key] = t('console.privacy.rules') + ' · ' + name(rule)
    }
    return fields
  }
  const base = view(original), theirs = view(remote), mine = view(local)
  // 仅当两侧 ID 序列不同时列出顺序，提交列用合并后的完整名单，包含远端新增的规则。
  const sameOrder = (policy: CodexPrivacyPolicy) => policy.rules.length === remote.rules.length && policy.rules.every((rule, index) => rule.id === remote.rules[index]!.id)
  if (!sameOrder(local)) {
    const order = (policy: CodexPrivacyPolicy) => policy.rules.map(rule => ({ id: rule.id, name: name(rule) }))
    theirs.order = order(remote)
    // 顺序只按 ID 取舍，改名不算调序。恢复对方删除的规则即使还原原顺序，也属于本次提交的变更。
    if (sameOrder(merged.value)) {
      base.order = order(original)
      mine.order = base.order
    } else {
      mine.order = order(merged.value)
      base.order = candidates.value?.orderConflict ? order(original) : theirs.order
    }
  }
  return { base, mine, theirs, labels }
})
// 保留本次修改的后果：覆盖多方修改（含本次删除了他人修改过的规则）、恢复他人删除的规则、顺序以本次为准
const consequence = computed(() => {
  const value = merge.value
  if (!value) return ''
  const overwrite = value.conflicts.filter(item => item.kind !== 'deletedByThem').length
  const restore = value.conflicts.filter(item => item.kind === 'deletedByThem').length
  // 先说动作，再按实际情况列出后果，最后说明未修改部分的去向
  return [
    t('console.privacy.merge.lead'),
    overwrite ? t('console.privacy.merge.overwrite', { count: overwrite }) : '',
    restore ? t('console.privacy.merge.restore', { count: restore }) : '',
    candidates.value?.orderConflict ? t('console.privacy.merge.orderKept') : '',
    t('console.privacy.merge.rest'),
  ].filter(Boolean).join(t('console.privacy.merge.separator'))
})
function formatField(path: string[], value: unknown) {
  if (path[0] === 'onError' && typeof value === 'string') return t(value === 'skip_rule' ? 'console.privacy.failure.skip_rule' : 'console.privacy.vd9f67ccf61')
  if (path[0]?.startsWith('rule:')) {
    if (Array.isArray(value)) return ruleText(value[0])
    return t(conflictView.value && Object.hasOwn(conflictView.value.base, path[0]) ? 'console.deleted' : 'console.comparison.unset')
  }
  if (path[0] === 'order' && Array.isArray(value)) {
    return value.length ? value.map(({ name }, index) => (index + 1) + ' · ' + name).join('\n') : t('console.privacy.empty')
  }
}
function edit(item: PrivacyRule | null) { if (!saving.value) { rule.value = item; editor.value = true } }
function stage(item: PrivacyRule) {
  if (!draft.value || saving.value) return
  const index = draft.value.rules.findIndex(value => value.id === item.id)
  if (index < 0) draft.value.rules.push(item); else draft.value.rules[index] = item
  editor.value = false
}
function duplicate(item: PrivacyRule) {
  if (!draft.value || saving.value || totalSteps.value + item.steps.length > 32) return
  draft.value.rules.push({ ...clone(item), id: crypto.randomUUID(), name: item.name, enabled: false })
}
function move(id: string, offset: number) {
  if (filtering.value || saving.value) return
  const rows = draft.value!.rules, index = rows.findIndex(item => item.id === id), next = index + offset
  if (next < 0 || next >= rows.length) return
  const [item] = rows.splice(index, 1); rows.splice(next, 0, item!)
}
const overSteps = computed(() => Math.max(0, totalSteps.value - MAX_STEPS))
function closePreview() { previewController.abort(); trying.value = false; previewing.value = false; sample.value = ''; preview.value = null; previewError.value = '' }
async function runPreview() {
  // 试运行同样编译整份策略，超出步骤上限时服务端会拒绝
  if (!draft.value || previewing.value || overSteps.value) return
  let input: PrivacySample
  try {
    input = JSON.parse(sample.value)
    if (!input || typeof input !== 'object' || !Object.hasOwn(input, 'body') || !input.headers || typeof input.headers !== 'object' || Array.isArray(input.headers)
      || !Object.values(input.headers).every(value => Array.isArray(value) && value.every(item => typeof item === 'string'))
      || !(input.turnMetadata === null || typeof input.turnMetadata === 'string')) throw new Error()
  } catch { previewError.value = t('console.privacy.sampleInvalid'); return }
  previewController.abort(); previewController = new AbortController(); const signal = previewController.signal
  previewing.value = true; previewError.value = ''; preview.value = null
  try {
    // 样例只发往本机管理端的真实规则执行器，不持久化、不写通知或日志，也不访问上游。
    const result = await previewPrivacyPolicy({ policy: clone(draft.value), body: input.body, headers: input.headers, turnMetadata: input.turnMetadata }, { signal, silent: true })
    if (!signal.aborted) preview.value = result
  } catch (cause) { if (!signal.aborted) previewError.value = operationError(cause) }
  finally { if (!signal.aborted) previewing.value = false }
}

const MAX_STEPS=32, expanded=ref(new Set<string>()), pendingDelete=ref<string[] | null>(null)
// 删除只改草稿，保存前可撤销；摘要列出将删除的规则名称，不整串铺开。
const deleteItems = computed(() => (draft.value?.rules ?? []).filter(rule => pendingDelete.value?.includes(rule.id)).map(rule => ({ id: rule.id, label: rule.name, enabled: rule.enabled })))
function toggleExpand(id:string) { if(!expanded.value.delete(id)) expanded.value.add(id) }
const orderOf=(id:string) => draft.value!.rules.findIndex(rule=>rule.id===id)+1
function confirmDelete(){if(!saving.value&&pendingDelete.value&&draft.value){draft.value.rules=draft.value.rules.filter(rule=>!pendingDelete.value!.includes(rule.id));selected.value.clear();pendingDelete.value=null}}
const outcomes=computed(()=>preview.value?.outcomes.map(outcome=>({id:outcome.ruleId,name:draft.value?.rules.find(rule=>rule.id===outcome.ruleId)?.name??outcome.ruleId,status:outcome.status,matches:outcome.matches,reason:outcome.reason}))??[])
let previewTimer: ReturnType<typeof setTimeout> | undefined
watch([sample,trying],()=>{clearTimeout(previewTimer);previewController.abort();previewing.value=false;preview.value=null;if(trying.value&&sample.value.trim())previewTimer=setTimeout(()=>{void runPreview()},300)})
onScopeDispose(()=>clearTimeout(previewTimer))
</script>
<template>
  <div class="cp">
    <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
    <ConfigPublicationStatus :revision="baseline?.configRevision" />
    <div v-if="!baseline"><UButton :loading="loading" @click="load()">{{ t('console.retry') }}</UButton></div>
    <!-- 与系统设置页同一卡片式核对：冲突规则用统一冲突块列出，整体选择采用最新版本或保留本次修改 -->
    <ReconcileCard v-if="blocked" :title="t(issue === 'unknown' ? 'console.reconcile.unknownTitle' : 'console.reconcile.title')" :description="mergedSame ? undefined : t(issue === 'unknown' ? 'console.reconcile.unknownNotice' : 'console.reconcile.conflictNotice')">
      <ReconcilePanel :loading="loading" :error="error" @retry="load(true)">
        <template v-if="latest && merge">
          <ConfigComparison v-if="conflictView" show-adopted :baseline="conflictView.base" :before="conflictView.mine" :after="conflictView.theirs" :labels="conflictView.labels" :format="formatField" caption="" />
          <p v-if="!mergedSame" class="faint cp__hint">{{ consequence }}</p>
          <div class="cp__decide">
            <UButton v-if="mergedSame" variant="primary" :disabled="editor || saving" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton>
            <template v-else><UButton :disabled="editor || saving" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="!merged || editor || saving" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
          </div>
        </template>
      </ReconcilePanel>
    </ReconcileCard>
    <template v-if="draft">
    <Transition name="pbar"><div v-if="changed" class="cp__bar" role="region" :aria-label="t('console.settings.changed')">{{ t('console.privacy.v782aa86dfe') }} {{ totalSteps }} / {{ MAX_STEPS }} {{ t('console.privacy.va621b7cd7a') }}<div class="cp__ba"><UButton variant="ghost" :disabled="saving" @click="draft = clone(baseline!.policy)">{{ t('console.privacy.v926a50b98e') }}</UButton><UButton variant="primary" :loading="saving" :disabled="loading || blocked || editor || overSteps > 0" @click="save()">{{ t('console.privacy.v991bb7cfe5') }}</UButton></div></div></Transition>
    <UNotice v-if="overSteps" tone="warn">{{ t('console.privacy.merge.overSteps', { total: totalSteps, over: overSteps }) }}</UNotice>
    <!-- 状态条放控制整个规则列表的全局设置；规则数只在列表标题显示一次，步骤用量接近上限时转警告色 -->
    <PrivacyStatusBar>
      <label class="cp__item"><b>{{ t('console.privacy.enabled') }}</b><USwitch v-model="draft.enabled" :disabled="saving" :label="t('console.privacy.enabled')" /></label>
      <label class="cp__item"><b>{{ t('console.privacy.onError') }}</b><USelect v-model="draft.onError" :disabled="saving" :aria-label="t('console.privacy.onError')" :options="[{ label: t('console.privacy.failure.skip_rule'), value: 'skip_rule' }, { label: t('console.privacy.vd9f67ccf61'), value: 'reject_request' }]" /></label>
      <template #actions><span class="ps-kv" :title="t('console.privacy.overviewStepsLimit')"><i>{{ t('console.privacy.overviewSteps') }}</i><b class="mono" :class="{ 'is-warn': totalSteps >= MAX_STEPS - 4 }">{{ totalSteps }} / {{ MAX_STEPS }}</b></span></template>
    </PrivacyStatusBar>

    <ListPanel :inert="saving" :title="t('console.privacy.vccd4f2abbc')" :count="draft.rules.length" :description="t('console.privacy.v4e189a9fcd')">
      <template #toolbar>
        <ListToolbar>
          <template #filters>
            <UInput v-model="search" :placeholder="t('console.privacy.v7866eeb66b')" :aria-label="t('console.privacy.search')" clearable><template #icon><Search :size="14" /></template></UInput>
            <USelect v-model="status" :aria-label="t('console.backup.columns.status')" :options="[{ label: t('console.backup.status.all'), value: 'all' }, { label: t('console.guard.ruleFields.enabled'), value: 'on' }, { label: t('console.dashboard.poolStates.disabled'), value: 'off' }]" />
          </template>
          <template #actions>
            <USelect :model-value="''" :aria-label="t('console.privacy.addPreset')" :options="[{ label: t('console.privacy.addPreset'), value: '' }, ...presets.map(x => ({ label: x.name, value: x.key }))]" @update:model-value="addPreset" />
            <UButton :disabled="overSteps > 0" @click="trying = true"><template #icon><Play :size="13" /></template>{{ t('console.privacy.v3a09f7ce81') }}</UButton>
            <UButton variant="primary" @click="edit(null)"><template #icon><Plus :size="15" /></template>{{ t('console.privacy.create') }}</UButton>
          </template>
        </ListToolbar>
      </template>
      <template v-if="selected.size" #bulk>
        <BulkBar :count="selected.size" @clear="selected.clear()">
          <UButton size="sm" @click="bulk(true)">{{ t('console.guard.ruleFields.enabled') }}</UButton>
          <UButton size="sm" @click="bulk(false)">{{ t('console.dashboard.poolStates.disabled') }}</UButton>
          <UButton size="sm" variant="danger" @click="pendingDelete = [...selected]">{{ t('console.key.action.delete') }}</UButton>
        </BulkBar>
      </template>

      <!-- 已恢复的规则在后台刷新期间继续显示，不重新切换为首次加载的骨架屏。 -->
      <UTable
        :columns="columns" :rows="visibleRules" :loading="loading && !baseline" selectable
        :selected="selected" :all-selected="allSelected" :some-selected="someSelected"
        expandable :expanded="expanded" @row-click="r => toggleExpand(r.id)" @toggle-expand="toggleExpand" @toggle="toggle" @toggle-all="toggleAll"
      >
        <template #cell-order="{ row }"><span class="mono muted">{{ orderOf(row.id) }}</span></template>
        <template #cell-name="{ row }"><b>{{ row.name }}</b></template>
        <template #cell-steps="{ row }"><div class="cp__steps"><UBadge v-for="(s, i) in row.steps" :key="i">{{ t('console.privacy.scopeLabel.' + s.scope) }} · {{ t('console.privacy.action.' + s.action) }}</UBadge></div></template>
        <template #cell-enabled="{ row }"><span @click.stop><USwitch v-model="row.enabled" :label="t('console.privacy.v99ad84be57', { value0: row.name })" /></span></template>
        <template #cell-actions="{ row }">
          <div class="row-actions" @click.stop>
            <UIconButton :label="t('console.privacy.up')" size="sm" :disabled="filtering || orderOf(row.id) === 1" @click="move(row.id, -1)"><ArrowUp :size="15" /></UIconButton>
            <UIconButton :label="t('console.privacy.down')" size="sm" :disabled="filtering || orderOf(row.id) === draft.rules.length" @click="move(row.id, 1)"><ArrowDown :size="15" /></UIconButton>
            <UIconButton :label="t('console.privacy.edit')" size="sm" :tone="ACTION_TONE.edit" @click="edit(row)"><Pencil :size="15" /></UIconButton>
            <UIconButton :label="t('console.privacy.v42c1093cf6')" size="sm" @click="duplicate(row)"><Copy :size="15" /></UIconButton>
            <UIconButton :label="t('console.privacy.vc02fdcf208')" size="sm" :tone="ACTION_TONE.delete" @click="pendingDelete = [row.id]"><Trash2 :size="15" /></UIconButton>
          </div>
        </template>
        <template #expanded="{ row }">
          <!-- 步骤按执行顺序逐行排列，一步一行：范围 → 选择器 → 动作 → 变换，读起来就是这条规则的执行流程 -->
          <ExpandSection :title="t('console.privacy.steps')">
          <div class="cp__flow" role="table" :aria-label="t('console.privacy.vad6af9fc14', { value0: row.name })">
            <div class="cp__fh" role="row"><span>#</span><span>{{ t('console.privacy.scope') }}</span><span>{{ t('console.privacy.selector') }}</span><span>{{ t('console.audit.fields.action') }}</span><span>{{ t('console.privacy.vca4842bc9e') }}</span></div>
            <div v-for="(s, i) in row.steps" :key="i" class="cp__fr" role="row">
              <span class="cp__no mono">{{ i + 1 }}</span>
              <span><UBadge>{{ t('console.privacy.scopeLabel.' + s.scope) }}</UBadge></span>
              <code class="cp__code">{{ s.selector }}</code>
              <span class="cp__act">{{ t('console.privacy.action.' + s.action) }}</span>
              <span class="cp__tf">
                <template v-if="s.action === 'regex_replace'">
                  <code class="cp__code">{{ s.pattern }}</code><span class="cp__arrow">→</span><code class="cp__code is-out">{{ s.replacement || t('console.privacy.vfa8bc5e925') }}</code>
                  <UBadge v-if="s.caseInsensitive">{{ t('console.privacy.caseInsensitive') }}</UBadge>
                </template>
                <template v-else-if="s.action === 'set_value'">{{ t('console.privacy.v7470cc4526') }} <code class="cp__code is-out">{{ s.value ?? s.replacement }}</code></template>
                <template v-else-if="s.action === 'rename_key'">{{ t('console.privacy.v601a4d73e8') }} <code class="cp__code is-out">{{ s.replacement }}</code></template>
                <span v-else class="faint">{{ t('console.privacy.v263954290a') }}</span>
              </span>
            </div>
          </div>
          </ExpandSection>
        </template>
        <template #empty>
          <UEmpty v-if="filtering" :title="t('console.guard.noRules')" :hint="t('common.vc7334e90d4')" />
          <UEmpty v-else :title="t('console.privacy.v5689e08389')" :hint="t('console.privacy.v2b31f92167')">
            <template #action><UButton variant="primary" size="sm" @click="edit(null)">{{ t('console.privacy.create') }}</UButton></template>
          </UEmpty>
        </template>
      </UTable>
      <template #footer>
        <UPagination v-model:page="page" v-model:page-size="pageSize" :total="filteredRules.length" />
      </template>
    </ListPanel>

    <RuleEditorDialog :open="editor" :rule="rule" :other-steps="totalSteps - (rule?.steps.length ?? 0)" @close="editor = false" @save="stage" />

    <UDialog :open="!!pendingDelete" :title="t('console.privacy.vc02fdcf208')" :description="t('console.privacy.deleteRulesHint')" size="sm" @close="pendingDelete = null">
      <BatchSummary :title="t('console.privacy.ruleCount', { count: pendingDelete?.length ?? 0 })" :items="deleteItems"><template #meta="{ item }"><span :class="{ faint: !item.enabled }">{{ t(item.enabled ? 'console.enabled' : 'console.disabled') }}</span></template></BatchSummary>
      <template #footer>
        <UButton @click="pendingDelete = null">{{ t('console.cancel') }}</UButton>
        <UButton variant="danger" @click="confirmDelete">{{ t('common.actions.delete') }}</UButton>
      </template>
    </UDialog>

    <UDialog :open="trying" :title="t('console.privacy.v3a09f7ce81')" :description="t('console.privacy.vb4b87da950')" size="md" @close="closePreview">
      <UField :label="t('console.privacy.sample')" :hint="t('console.privacy.sampleHint')"><textarea v-model="sample" rows="5" class="mono cp__area" :aria-label="t('console.privacy.v1f7ed2799e')" /></UField>
      <UNotice v-if="previewError" tone="danger">{{ previewError }}</UNotice>
      <ul class="cp__out">
        <li v-for="o in outcomes" :key="o.id"><span>{{ o.name }}</span><StatusText :tone="o.reason ? 'danger' : o.matches ? 'ok' : 'neutral'">{{ o.reason || t('console.privacy.previewStatus.' + o.status) }}{{ o.matches ? t('console.privacy.v9e3964609f', { value0: o.matches }) : '' }}</StatusText></li>
      </ul>
      <template v-if="preview">
        <p class="faint">{{ t('console.privacy.previewOutput') }}</p>
        <pre class="mono cp__preview">{{ JSON.stringify({ body: preview.body, headers: preview.headers, turnMetadata: preview.turnMetadata }, null, 2) }}</pre>
      </template>
      <UNotice tone="info">{{ t('console.privacy.previewHint') }}</UNotice>
      <template #footer><UButton variant="primary" @click="closePreview">{{ t('common.vc0b3fbff51') }}</UButton></template>
    </UDialog>
    </template>
  </div>
</template>
<style scoped>
.cp { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--space-4); }
.cp__preview { max-height: 320px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; padding: var(--space-3); background: var(--surface-2); font-size: var(--text-xs); }
.cp__hint { margin: 0; font-size: var(--text-xs); }
.cp__decide { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: var(--space-2); }
.cp__item { display: flex; align-items: center; gap: var(--space-3); }
.cp__item b { font-weight: 600; }
.cp__bar { position: sticky; top: 0; z-index: var(--z-sticky); display: flex; align-items: center; gap: var(--space-3); padding: var(--space-2) var(--space-3); background: var(--warn-soft); border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent); border-radius: var(--radius-md); font-size: var(--text-sm); }
.cp__ba { margin-left: auto; display: flex; gap: var(--space-2); }
.cp__steps { display: flex; gap: 4px; flex-wrap: wrap; padding: 6px 0; }
.cp__flow { display: grid; grid-template-columns: 32px 120px minmax(160px, 1fr) 90px minmax(260px, 2fr); font-size: var(--text-sm); }
.cp__fh, .cp__fr { display: contents; }
.cp__fh > span { padding: 0 8px 8px; color: var(--text-3); font-size: var(--text-xs); font-weight: 600; }
.cp__fr > * { display: flex; align-items: center; gap: 8px; min-width: 0; padding: 8px; border-top: 1px solid var(--line); }
.cp__no { color: var(--text-3); }
.cp__act { color: var(--text-2); }
.cp__code { padding: 2px 6px; border-radius: var(--radius-sm); background: var(--surface-2); font-family: var(--font-mono); font-size: var(--text-xs); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cp__code.is-out { color: var(--ok); }
.cp__arrow { color: var(--text-3); }
.cp__tf { flex-wrap: wrap; }
.cp__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-xs); resize: vertical; }
.cp__out { margin: var(--space-3) 0; padding: 0; list-style: none; display: grid; gap: 6px; }
.cp__out li { display: flex; justify-content: space-between; align-items: center; font-size: var(--text-sm); }
</style>
