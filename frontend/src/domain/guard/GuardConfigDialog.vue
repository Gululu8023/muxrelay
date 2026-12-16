<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { UBadge, UButton, UDialog, UInput, UNotice, USegmented, USelect, USwitch } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import SettingList from '@/patterns/SettingList.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import { getGuardSettings, saveGuardSettings } from '@/api/modules/guard'
import type { GuardSettings, PromptGuardConfig } from '@/api/modules/guard'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { useToast } from '@/composables/useToast'
import { i18n, t } from '@/i18n'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
// 重复请求限制与学习证据都围绕拒绝事件、各自只有一两项配置，合并为「拒绝反馈」一页；
// 外部（概览卡片）仍按原分组打开，在此映射到合并后的页。
type Group = 'local' | 'review' | 'feedback'
const props = defineProps<{ open: boolean, group?: 'local' | 'review' | 'lock' | 'learning' }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const { confirm } = useConfirm()
const group = ref<Group>('local'), draft = ref<PromptGuardConfig | null>(null), baseline = ref<GuardSettings | null>(null), latest = ref<GuardSettings | null>(null)
const keyInput = ref(''), clearKey = ref(false), error = ref(''), busy = ref(false), loading = ref(false)
const recheck = ref<'versionConflict' | 'resultUnknown' | null>(null)
const blocked = computed(() => !!recheck.value)
const moderationOpen = ref(false), toast = useToast(), percentInputs = ref<Record<string, string>>({})
let controller: AbortController | undefined
const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
const keyState = computed(() => clearKey.value ? 'clear' : keyInput.value.trim() ? 'replace' : 'keep')
const changed = computed(() => !!draft.value && !!baseline.value && (!sameConfig(draft.value, baseline.value.config) || keyState.value !== 'keep'))
const keyDiscarded = ref(false)
// 密钥操作仅适用于录入时的复审地址。手动修改或合并引入的新地址都须重新确认密钥。
watch(() => draft.value?.reviewUrl, (url, previous) => {
  if (url === undefined || previous === undefined || url.trim() === previous.trim() || keyState.value === 'keep') return
  keyInput.value = ''; clearKey.value = false; keyDiscarded.value = true; group.value = 'review'
}, { flush: 'sync' })
function syncPercentInputs() {
  if (!draft.value) return
  percentInputs.value = { confidenceThresholdBps: String(draft.value.confidenceThresholdBps / 100), ...Object.fromEntries(Object.entries(draft.value.moderationThresholds).map(([key, value]) => [key, String(value / 100)])) }
}
function setPercent(key: string, value: string) {
  percentInputs.value[key] = value
  // 保留输入文本，拒绝多于两位小数；只能精确转换为整数基点，不能静默舍入。
  const parts = /^(\d+)(?:\.(\d{0,2}))?$/.exec(value)
  const bps = parts ? Number(parts[1]) * 100 + Number((parts[2] ?? '').padEnd(2, '0')) : NaN
  if (key === 'confidenceThresholdBps') draft.value!.confidenceThresholdBps = bps
  else draft.value!.moderationThresholds[key] = bps
}
function apply(value: GuardSettings) { baseline.value = clone(value); draft.value = clone(value.config); latest.value = null; recheck.value = null; keyInput.value = ''; clearKey.value = false; keyDiscarded.value = false; syncPercentInputs() }
// 首次过期的回读已有详情或错误，直接用于核对。只有其他冲突、重提失败或结果未知才另读。
watch(blocked, value => { if (value && !latest.value && !error.value) void load(true) })
async function readSettings(signal: AbortSignal, check: boolean) {
  try {
    const value = await getGuardSettings({ signal, silent: true })
    if (signal.aborted) return
    if (check) latest.value = value
    else apply(value)
    return value
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
}
async function load(check = false) {
  if (busy.value || loading.value) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal
  loading.value = true; error.value = ''
  await readSettings(signal, check)
  if (!signal.aborted) loading.value = false
}
watch(() => props.open, open => {
  controller?.abort(); busy.value = false; loading.value = false; error.value = ''; baseline.value = null; draft.value = null; latest.value = null; recheck.value = null
  keyInput.value = ''; clearKey.value = false; moderationOpen.value = false
  if (open) { group.value = props.group === 'lock' || props.group === 'learning' ? 'feedback' : props.group ?? 'local'; void load() }
})
onScopeDispose(() => { controller?.abort(); keyInput.value = '' })
async function confirmClose() { return !busy.value && (!changed.value || await confirm(t('console.guard.unsaved'))) }
async function close() { if (await confirmClose()) emit('close') }
onBeforeRouteLeave(() => !props.open || confirmClose())
const keyCount = computed(() => clearKey.value ? 0 : keyInput.value.trim() ? new Set(keyInput.value.split(/[\s,;]+/).filter(Boolean)).size : latest.value?.config.apiKeyCount ?? baseline.value?.config.apiKeyCount ?? 0)
const numeric = ['threshold', 'strictThreshold', 'reviewMaxConcurrent', 'timeoutSeconds', 'maxTextChars', 'conversationLockTtlHours'] as const
const limits = { threshold: [1, 1000], strictThreshold: [1, 1000], reviewMaxConcurrent: [1, 64], timeoutSeconds: [1, 60], maxTextChars: [1, 262144], conversationLockTtlHours: [1, 720] } as const
const fieldGroup: Record<(typeof numeric)[number], Group> = { threshold: 'local', strictThreshold: 'local', reviewMaxConcurrent: 'review', timeoutSeconds: 'review', maxTextChars: 'review', conversationLockTtlHours: 'feedback' }
function validate(d: PromptGuardConfig, base: PromptGuardConfig, keys: number) {
  const out: Record<string, string> = {}
  for (const key of numeric) if (!Number.isInteger(d[key]) || d[key] < limits[key][0] || d[key] > limits[key][1]) out[key] = t('console.guard.range', { min: limits[key][0], max: limits[key][1] })
  if (d.strictThreshold < d.threshold) out.strictThreshold = t('console.guard.strictThresholdError')
  if (!Number.isInteger(d.confidenceThresholdBps) || d.confidenceThresholdBps < 1 || d.confidenceThresholdBps > 10000 || Object.values(d.moderationThresholds).some(value => !Number.isInteger(value) || value < 1 || value > 10000)) out.confidenceThresholdBps = t('console.guard.percentError')
  if (d.reviewEnabled && (!d.reviewUrl.trim() || !d.reviewModel.trim() || keys === 0)) out.reviewUrl = t('console.guard.reviewRequired')
  // 服务端省略密钥会沿用已保存的整组密钥，不能随着地址变更将它们转交给另一个服务。
  if (base.apiKeyCount && d.reviewUrl.trim() !== base.reviewUrl.trim() && keyState.value === 'keep') out.reviewApiKey = t('console.guard.keyUrlChanged')
  if (keys > 64 || new TextEncoder().encode(keyInput.value).length > 65536) out.reviewApiKey = t('console.guard.keyLimit')
  return out
}
const errors = computed<Record<string, string>>(() => draft.value && baseline.value ? validate(draft.value, baseline.value.config, keyCount.value) : {})
const groupErrors = (value: Group) => Object.keys(errors.value).filter(key => (fieldGroup[key as keyof typeof fieldGroup] ?? 'review') === value).length
const number = (value: string) => value.trim() ? Number(value) : NaN
// 普通配置按字段合并，复审密钥单独展示操作和数量，不能据此推断密钥内容相同。
const COMPARE_FIELDS = ['enabled', 'mode', 'localAction', 'threshold', 'strictThreshold', 'strictTerminalEnabled', 'reviewEnabled', 'reviewFailClosed', 'reviewMaxConcurrent', 'reviewRequestMode', 'moderationThresholds', 'scope', 'reviewUrl', 'reviewModel', 'timeoutSeconds', 'confidenceThresholdBps', 'maxTextChars', 'disabledRules', 'conversationLockEnabled', 'conversationLockTtlHours', 'learningEnabled', 'learningModel'] as const
const compareLabels = computed(() => Object.fromEntries(COMPARE_FIELDS.filter(key => i18n.global.te('console.guard.fields.' + key)).map(key => [key, t('console.guard.fields.' + key)])))
// 对比表回传：已没有待取舍的差异（含复审密钥未变）时，底栏只给一个完成按钮
const resolved = ref(false)
const keptConfig = computed(() => baseline.value && draft.value && latest.value && mergeConfig(baseline.value.config, draft.value, latest.value.config))
const saveOnKeep = computed(() => keyState.value === 'keep' || keptConfig.value?.reviewUrl.trim() === draft.value?.reviewUrl.trim())
function reconcile(keep: boolean) {
  if (busy.value || loading.value || !latest.value || !keptConfig.value) return
  // 使用最新版本即放弃草稿（含未提交的复审密钥），本身就是确认：直接关闭（不再询问未保存修改）并刷新，不再回到表单。
  if (!keep) { emit('saved'); emit('close'); return }
  const submit = saveOnKeep.value
  draft.value = keptConfig.value
  baseline.value = clone(latest.value); latest.value = null; recheck.value = null; syncPercentInputs()
  error.value = ''
  // 合并换址时同步清除了密钥操作，先让操作者对新地址重新确认，不能只保存剩余字段。
  if (!submit) return
  if (!changed.value) { emit('saved'); emit('close'); return }
  return save(true)
}
// 从停用或观察切到强制时，不能顺带启用另一侧改动的阻断、复审失败关闭或会话锁。
const reviewConditions = ['enabled', 'mode', 'reviewEnabled', 'reviewFailClosed'] as const
const relatedFields = [
  ['enabled', 'mode', 'localAction', 'threshold', 'strictThreshold', 'strictTerminalEnabled', 'disabledRules'],
  [...reviewConditions, 'scope', 'reviewRequestMode', 'reviewModel', 'confidenceThresholdBps', 'moderationThresholds'],
  // 三项限制都可能触发复审失败，彼此仍可独立调整。
  [...reviewConditions, 'reviewMaxConcurrent'],
  [...reviewConditions, 'timeoutSeconds'],
  [...reviewConditions, 'maxTextChars'],
  ['reviewRequestMode', 'learningEnabled', 'learningModel'],
  ['enabled', 'mode', 'conversationLockEnabled', 'conversationLockTtlHours'],
] as const
function canMerge(base: PromptGuardConfig, mine: PromptGuardConfig, remote: PromptGuardConfig, merged: PromptGuardConfig) {
  // 密钥只写。数量变化可提示风险，数量相同不能证明密钥相同；任一侧换地址也必须人工核对。
  if (keyState.value !== 'keep' || mine.reviewUrl !== base.reviewUrl || remote.reviewUrl !== base.reviewUrl
    || remote.hasApiKey !== base.hasApiKey || remote.apiKeyCount !== base.apiKeyCount) return false
  return relatedFields.every(fields => {
    const equal = (a: PromptGuardConfig, b: PromptGuardConfig) => fields.every(key => sameConfig(a[key], b[key]))
    return equal(base, mine) || equal(base, remote) || equal(mine, remote)
  }) && !Object.keys(validate(merged, remote, remote.apiKeyCount)).length
}
async function save(confirmed = false) {
  if (!draft.value || !baseline.value || busy.value || loading.value || blocked.value) return
  if (Object.keys(errors.value).length) { group.value = (['local', 'review', 'feedback'] as Group[]).find(value => groupErrors(value))!; return }
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; busy.value = true; error.value = ''
  try {
    // 以首次提交的密钥操作为准，回读期间输入发生变化也不能把凭据带入重提。
    const current = baseline.value, mine = clone(draft.value), keyOperation = keyState.value
    const saved = await updateWithMerge({
      signal, current, confirmed, draft: mine, config: value => value.config,
      read: () => readSettings(signal, true),
      canMerge: (merged, remote) => keyOperation === 'keep' && sameConfig(mine, draft.value)
        && canMerge(current.config, mine, remote, merged),
      rebase: (version, merged) => {
        baseline.value = clone(version); draft.value = merged; latest.value = null; syncPercentInputs()
      },
      update: async (version, values) => {
        // 省略表示保留，空字符串表示清除；只写凭据只加入本次请求，不进入合并草稿。
        const config = clone(values)
        delete config.reviewApiKey
        if (keyOperation === 'clear') config.reviewApiKey = ''
        else if (keyOperation === 'replace') config.reviewApiKey = keyInput.value
        const value = await saveGuardSettings({ configRevision: version.configRevision, config }, { signal, silent: true })
        if (!signal.aborted) apply(value)
      },
    })
    if (signal.aborted) return
    if (!saved) { recheck.value = 'versionConflict'; return }
    if (latest.value) apply(latest.value)
    toast.push(t('console.saved'), 'success'); emit('saved'); emit('close')
  } catch (cause) {
    if (!signal.aborted) {
      const status = cause instanceof ApiError ? cause.status : 0
      if (status >= 400 && status < 500 && ![408, 409].includes(status)) error.value = operationError(cause)
      else recheck.value = status === 409 ? 'versionConflict' : 'resultUnknown'
    }
  } finally { if (!signal.aborted) busy.value = false }
}

const GROUPS = computed(() => (['local', 'review', 'feedback'] as const).map(value => ({ value, label: t('console.guard.groups.' + value) })))
function groupOn(value: Group) { const d = draft.value; return !!d && (value === 'local' ? d.enabled : value === 'review' ? d.reviewEnabled : d.conversationLockEnabled || d.learningEnabled) }
function num(key: (typeof numeric)[number]) { return computed({ get: () => draft.value && Number.isFinite(draft.value[key]) ? String(draft.value[key]) : '', set: value => { draft.value![key] = number(value) } }) }
const threshold = num('threshold'), strictThreshold = num('strictThreshold'), concurrency = num('reviewMaxConcurrent'), timeout = num('timeoutSeconds'), maxChars = num('maxTextChars'), lockHours = num('conversationLockTtlHours')
const confidence = computed({ get: () => percentInputs.value.confidenceThresholdBps ?? '', set: value => setPercent('confidenceThresholdBps', value) })
</script>
<template>
  <!-- lg 宽；右栏高度固定、只在右栏内滚动，切换分组时弹窗尺寸不变。字段用设置行（与系统设置一致），
       依赖开关的字段置灰保留而不隐藏；右栏首个分组不再写与左侧导航相同的标题 -->
  <UDialog :open="open" :title="t('console.guard.config')" :description="recheck ? undefined : t('console.guard.v4726205c1d')" size="lg" @close="close()">
        <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!draft" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <ReconcilePanel v-if="recheck" :notice="resolved ? undefined : t(recheck === 'versionConflict' ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice')" :loading="loading" :error="error" @retry="load(true)">
      <template v-if="latest && draft && baseline">
        <ConfigComparison v-model:resolved="resolved" :keep-hint="saveOnKeep" :baseline="baseline.config" :before="draft" :after="latest.config" :fields="COMPARE_FIELDS" :labels="compareLabels" :pending-secret="keyState !== 'keep' || baseline.config.apiKeyCount !== latest.config.apiKeyCount" caption="" />
        <div class="gc__key">
          <span>{{ t('console.guard.currentKeyCount', { count: latest.config.apiKeyCount }) }}</span>
          <StatusText :tone="keyState === 'clear' ? 'danger' : keyState === 'replace' ? 'warn' : 'neutral'">{{ t('console.guard.keyState.' + keyState) }}</StatusText>
          <span>{{ t('console.guard.pendingKeyCount', { count: keyCount }) }}</span>
        </div>
        <p class="faint gc__key">{{ t('console.guard.reconcileHint') }}</p>
      </template>
    </ReconcilePanel>
<div v-if="draft" v-show="!blocked" class="gc">
      <nav class="gc__nav" :aria-label="t('console.guard.configGroups')">
        <button v-for="g in GROUPS" :key="g.value" type="button" :class="{ 'is-on': group === g.value }" @click="group = g.value">
          <span class="gc__st" :class="{ 'is-off': !groupOn(g.value) }">{{ groupOn(g.value) ? t('console.guard.v39eae64cfc') : t('console.guard.v5d0ae622f6') }}</span>{{ g.label }}
          <UBadge v-if="groupErrors(g.value)" tone="danger">{{ groupErrors(g.value) }}</UBadge>
        </button>
      </nav>

      <fieldset class="gc__body" :disabled="busy || loading" :inert="busy || loading">
        <template v-if="group === 'local'">
          <SettingList :bleed="false">
            <SettingRow id="gc-on" :label="t('console.guard.fields.enabled')" :description="t('console.guard.ve1e99329f5')"><USwitch v-model="draft!.enabled" :label="t('console.guard.fields.enabled')" /></SettingRow>
            <SettingRow id="gc-mode" :label="t('console.guard.fields.mode')" :description="draft!.mode === 'observe' ? t('console.guard.v919be86fa8') : t('console.guard.vcec3312ddf')" :class="{ 'is-warn': draft!.mode === 'observe' }"><USegmented v-model="draft!.mode" :options="[{ label: t('console.guard.mode.observe'), value: 'observe' }, { label: t('console.guard.mode.enforce'), value: 'enforce' }]" :aria-label="t('console.guard.fields.mode')" /></SettingRow>
            <SettingRow id="gc-act" :label="t('console.guard.v94869cb540')"><USegmented v-model="draft!.localAction" :options="[{ label: t('console.guard.v8ed524612f'), value: 'warn' }, { label: t('console.guard.profileColumns.blocked'), value: 'block' }]" :aria-label="t('console.guard.v94869cb540')" /></SettingRow>
            <SettingRow id="gc-th" :label="t('console.guard.fields.threshold')" :description="errors.threshold || t('console.guard.vcc5c38e363')" :class="{ 'is-err': errors.threshold }"><UInput v-model="threshold" type="number" align="end" :aria-label="t('console.guard.fields.threshold')" mono /></SettingRow>
          </SettingList>
          <SettingList :bleed="false" :title="t('console.guard.v1fa597eb85')">
            <SettingRow id="gc-strict" :label="t('console.guard.fields.strictTerminalEnabled')" :description="t('console.guard.vcd03660f2b')"><USwitch v-model="draft!.strictTerminalEnabled" :label="t('console.guard.fields.strictTerminalEnabled')" /></SettingRow>
            <SettingRow id="gc-sth" :label="t('console.guard.fields.strictThreshold')" :description="errors.strictThreshold || (draft!.strictTerminalEnabled ? t('console.guard.v2574baaeeb') : t('console.guard.v620a7ba114'))" :dimmed="!draft!.strictTerminalEnabled" :class="{ 'is-err': errors.strictThreshold }"><UInput v-model="strictThreshold" type="number" align="end" :disabled="!draft!.strictTerminalEnabled" :aria-label="t('console.guard.fields.strictThreshold')" mono /></SettingRow>
          </SettingList>
        </template>

        <template v-else-if="group === 'review'">
          <p class="gc__lead">{{ t('console.guard.v566322dc34') }}</p>
          <UNotice v-if="keyDiscarded && keyState === 'keep'" tone="warn">{{ t('console.guard.keyDiscarded') }}</UNotice>
          <SettingList :bleed="false">
            <SettingRow id="gc-rv" :label="t('console.guard.fields.reviewEnabled')" :description="draft!.reviewEnabled ? t('console.guard.vc19a51e622') : t('console.guard.vdc6b8ca001')"><USwitch v-model="draft!.reviewEnabled" :label="t('console.guard.fields.reviewEnabled')" /></SettingRow>
            <SettingRow id="gc-scope" :label="t('console.guard.fields.scope')" :dimmed="!draft!.reviewEnabled"><USelect v-model="draft!.scope" :disabled="!draft!.reviewEnabled" :options="[{ label: t('console.guard.v13675a46f3'), value: 'local_candidates' }, { label: t('console.guard.scope.all'), value: 'all' }]" :aria-label="t('console.guard.fields.scope')" /></SettingRow>
            <SettingRow id="gc-fmt" :label="t('console.guard.v77ff204272')" :dimmed="!draft!.reviewEnabled"><USelect v-model="draft!.reviewRequestMode" :disabled="!draft!.reviewEnabled" :options="[{ label: 'Chat Completions', value: 'chat_completions' }, { label: 'Moderations', value: 'moderations' }]" :aria-label="t('console.guard.v77ff204272')" /></SettingRow>
            <SettingRow id="gc-url" :label="t('console.guard.fields.reviewUrl')" :description="errors.reviewUrl || t('console.guard.vfcd42b189c')" :dimmed="!draft!.reviewEnabled" :class="{ 'is-err': errors.reviewUrl }">
              <template #below><UInput v-model="draft!.reviewUrl" :disabled="!draft!.reviewEnabled" :placeholder="draft!.reviewRequestMode === 'chat_completions' ? 'https://…/v1/chat/completions' : 'https://…/v1/moderations'" :aria-label="t('console.guard.fields.reviewUrl')" mono /></template>
            </SettingRow>
            <SettingRow id="gc-model" :label="t('console.guard.fields.reviewModel')" :description="errors.reviewModel || undefined" :dimmed="!draft!.reviewEnabled" :class="{ 'is-err': errors.reviewModel }"><UInput v-model="draft!.reviewModel" class="is-wide" :disabled="!draft!.reviewEnabled" :aria-label="t('console.guard.fields.reviewModel')" mono /></SettingRow>
            <SettingRow id="gc-key" :label="t('console.guard.fields.reviewApiKey')" :description="errors.reviewApiKey || t('console.guard.v96f67b1c6d')" :dimmed="!draft!.reviewEnabled" :class="{ 'is-err': errors.reviewApiKey }">
              <template #below>
                <UInput v-model="keyInput" name="guard-review-api-key" type="password" autocomplete="new-password" :disabled="clearKey || !draft!.reviewEnabled" :placeholder="baseline?.config.apiKeyCount ? t('console.guard.v214f49053d') : t('console.guard.v44cf8ef365')" :aria-label="t('console.guard.fields.reviewApiKey')" mono />
                <div class="gc__key"><span class="faint">{{ t('console.guard.v915e0a0219') }}</span><StatusText :tone="keyState === 'clear' ? 'danger' : keyState === 'replace' ? 'warn' : keyState === 'keep' ? 'ok' : 'neutral'">{{ t('console.guard.keyState.' + keyState) }} · {{ keyCount }} {{ t('console.guard.v3a116815bc') }}</StatusText><UButton v-if="baseline?.config.apiKeyCount || clearKey" size="sm" variant="ghost" @click="clearKey = !clearKey">{{ clearKey ? t('console.guard.vce1a8af929') : t('console.guard.va44ab14f93') }}</UButton></div>
              </template>
            </SettingRow>
            <SettingRow id="gc-fail" :label="t('console.guard.v3b5e5025a2')" :description="t('console.guard.v7bc475ac5c')" :dimmed="!draft!.reviewEnabled"><USwitch v-model="draft!.reviewFailClosed" :disabled="!draft!.reviewEnabled" :label="t('console.guard.v3b5e5025a2')" /></SettingRow>
          </SettingList>
          <SettingList :bleed="false" :title="t('console.guard.va42c8d6a89')" :description="draft!.reviewRequestMode === 'moderations' ? t('console.guard.v5b84171145') : undefined">
            <SettingRow id="gc-cc" :label="t('console.guard.fields.reviewMaxConcurrent')" :description="errors.reviewMaxConcurrent || t('console.guard.vda8d65aacb')" :dimmed="!draft!.reviewEnabled" :class="{ 'is-err': errors.reviewMaxConcurrent }"><UInput v-model="concurrency" type="number" align="end" :disabled="!draft!.reviewEnabled" :aria-label="t('console.guard.fields.reviewMaxConcurrent')" mono /></SettingRow>
            <SettingRow id="gc-to" :label="t('console.guard.v91b1accfe1')" :description="errors.timeoutSeconds || t('console.guard.v64bf22306d')" :dimmed="!draft!.reviewEnabled" :class="{ 'is-err': errors.timeoutSeconds }"><UInput v-model="timeout" type="number" align="end" :unit="t('console.units.seconds')" :disabled="!draft!.reviewEnabled" :aria-label="t('console.guard.v91b1accfe1')" mono /></SettingRow>
            <SettingRow id="gc-mc" :label="t('console.guard.vda7512fd67')" :description="errors.maxTextChars || t('console.guard.v9766e548ee')" :dimmed="!draft!.reviewEnabled" :class="{ 'is-err': errors.maxTextChars }"><UInput v-model="maxChars" type="number" align="end" :disabled="!draft!.reviewEnabled" :aria-label="t('console.guard.vda7512fd67')" mono /></SettingRow>
            <SettingRow id="gc-conf" :label="t('console.guard.v62a979dc3d')" :description="errors.confidenceThresholdBps || (draft!.reviewRequestMode === 'chat_completions' ? t('console.guard.v62f500bec0') : t('console.guard.v85ecaa1353'))" :dimmed="!draft!.reviewEnabled || draft!.reviewRequestMode !== 'chat_completions'" :class="{ 'is-err': errors.confidenceThresholdBps }"><UInput v-model="confidence" type="number" align="end" unit="%" :disabled="!draft!.reviewEnabled || draft!.reviewRequestMode !== 'chat_completions'" :aria-label="t('console.guard.v62a979dc3d')" mono /></SettingRow>
<SettingRow v-if="draft!.reviewRequestMode === 'moderations'" id="guard-moderation" :label="t('console.guard.moderationThresholds')" :dimmed="!draft!.reviewEnabled"><UButton :disabled="!draft!.reviewEnabled" @click="moderationOpen = !moderationOpen">{{ t('console.guard.configure') }}</UButton></SettingRow><template v-if="moderationOpen && draft!.reviewRequestMode === 'moderations'"><SettingRow v-for="(_, category) in draft!.moderationThresholds" :id="'moderation-' + category" :key="category" :label="category" :dimmed="!draft!.reviewEnabled"><UInput :model-value="percentInputs[category] ?? ''" type="number" unit="%" :disabled="!draft!.reviewEnabled" :aria-label="category" @update:model-value="value => setPercent(category, value)" /></SettingRow></template>
          </SettingList>
        </template>

        <template v-else>
          <SettingList :bleed="false" :title="t('console.guard.groups.lock')" :description="t('console.guard.v7a78c7b9fe')">
            <SettingRow id="gc-lock" :label="t('console.guard.fields.conversationLockEnabled')" :description="draft!.conversationLockEnabled ? undefined : t('console.guard.v567ddbef1c')"><USwitch v-model="draft!.conversationLockEnabled" :label="t('console.guard.fields.conversationLockEnabled')" /></SettingRow>
            <SettingRow id="gc-lh" :label="t('console.guard.v3252ee16b3')" :description="errors.conversationLockTtlHours || t('console.guard.vbae9cf0407')" :dimmed="!draft!.conversationLockEnabled" :class="{ 'is-err': errors.conversationLockTtlHours }"><UInput v-model="lockHours" type="number" align="end" :unit="t('console.units.hours')" :disabled="!draft!.conversationLockEnabled" :aria-label="t('console.guard.v3252ee16b3')" mono /></SettingRow>
          </SettingList>
          <SettingList :bleed="false" :title="t('console.guard.groups.learning')" :description="t('console.guard.va98c750283')">
            <SettingRow id="gc-learn" :label="t('console.guard.v8891ea4fff')" :description="t('console.guard.v5c91f24dfd')"><USwitch v-model="draft!.learningEnabled" :label="t('console.guard.v8891ea4fff')" /></SettingRow>
            <SettingRow id="gc-lm" :label="t('console.guard.fields.learningModel')" :description="draft!.reviewRequestMode === 'moderations' ? t('console.guard.v9ed53f0589') : t('console.guard.v4b47e6480f')" :dimmed="!draft!.learningEnabled || draft!.reviewRequestMode !== 'moderations'"><UInput v-model="draft!.learningModel" class="is-wide" :disabled="!draft!.learningEnabled || draft!.reviewRequestMode !== 'moderations'" :aria-label="t('console.guard.fields.learningModel')" mono /></SettingRow>
          </SettingList>
        </template>
      </fieldset>
    </div>

    <template #footer>
      <span class="gc__state faint">{{ Object.keys(errors).length ? t('console.guard.v17656d30f5') : changed ? t('console.guard.v2fb2610a09') : t('console.guard.vaf5d747ce3') }}</span>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <UButton v-if="!blocked" @click="close()">{{ t('console.cancel') }}</UButton>
      <UButton v-if="blocked && resolved" variant="primary" :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else-if="blocked"><UButton :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="!latest" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
      <UButton v-else variant="primary" :loading="busy" :disabled="!draft || loading || blocked || !changed || Object.keys(errors).length > 0" @click="save()">{{ t('console.save') }}</UButton>
    </template>
  </UDialog>
</template>

<style scoped>
/* 正文内边距由导航与右栏各自负责；右栏固定高度，内容多时只在右栏内滚动 */
.gc { display: grid; grid-template-columns: 168px minmax(0, 1fr); height: min(560px, 70vh); margin: calc(var(--space-4) * -1); }
@container (max-width: 600px) { .gc { grid-template-columns: 1fr; height: auto; } }
.gc__nav { display: grid; gap: 2px; align-content: start; padding: var(--space-3); border-right: 1px solid var(--line); background: var(--surface-2); }
.gc__nav button { display: flex; align-items: center; gap: 8px; height: calc(var(--control-h) + 2px); padding: 0 var(--space-3); border: 0; border-radius: var(--radius-md); background: none; color: var(--text-2); font-weight: 550; text-align: left; cursor: pointer; }
.gc__nav button:hover { background: var(--surface-hover); }
.gc__nav button.is-on { background: var(--accent-soft); color: var(--accent-text); }
.gc__st { font-size: var(--text-xs); padding: 0 6px; border-radius: var(--radius-pill); background: var(--ok-soft); color: var(--ok); }
.gc__st.is-off { background: var(--surface); color: var(--text-3); }
.gc__body { min-width: 0; overflow: auto; padding-bottom: var(--space-3); }
.gc__lead { margin: 0; padding: var(--space-3) var(--pad-card) 0; font-size: var(--fs-hint); color: var(--text-3); }
.gc__key { display: flex; align-items: center; gap: var(--space-3); margin-top: var(--space-2); font-size: var(--text-sm); }
.gc__state { margin-right: auto; font-size: var(--text-sm); }
:deep(.sr.is-err p) { color: var(--danger); }
:deep(.sr.is-warn p) { color: var(--warn); }
fieldset.gc__body { border: 0; padding: 0; margin: 0; }
</style>
