<script setup lang="ts">
import { computed, nextTick, ref, watch, onScopeDispose } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { UButton, UDialog, UInput, UNotice, USegmented, USwitch } from '@/ui'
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
// 三张固定卡片：运行设置（总开关与模式，同时决定限制是否生效）、本地判定、拒绝反馈（限制与样本都发生在拒绝之后）。
// group 只决定打开后滚动到哪张卡片；会话限制与拒绝样本同在拒绝反馈卡片。
const props = defineProps<{ open: boolean, group?: 'local' | 'lock' | 'learning' }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const { confirm } = useConfirm()
const body = ref<HTMLElement | null>(null)
async function reveal(id: string, block: ScrollLogicalPosition) { await nextTick(); body.value?.querySelector('#' + id)?.scrollIntoView({ block }) }
const draft = ref<PromptGuardConfig | null>(null), baseline = ref<GuardSettings | null>(null), latest = ref<GuardSettings | null>(null)
const error = ref(''), busy = ref(false), loading = ref(false)
const recheck = ref<'versionConflict' | 'resultUnknown' | null>(null)
const blocked = computed(() => !!recheck.value)
const toast = useToast()
let controller: AbortController | undefined
const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
// 刚把已启用的会话限制关掉时提示现有限制会暂停，其余情况说明限制的作用范围。
const lockPausing = computed(() => !!baseline.value?.config.conversationLockEnabled && !!draft.value && !draft.value.conversationLockEnabled)
const changed = computed(() => !!draft.value && !!baseline.value && !sameConfig(draft.value, baseline.value.config))
function apply(value: GuardSettings) { baseline.value = clone(value); draft.value = clone(value.config); latest.value = null; recheck.value = null }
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
  if (open) void load().then(() => { if (props.open && (props.group === 'lock' || props.group === 'learning')) void reveal('gc-sec-feedback', 'start') })
})
onScopeDispose(() => { controller?.abort() })
async function confirmClose() { return !busy.value && (!changed.value || await confirm(t('console.guard.unsaved'))) }
async function close() { if (await confirmClose()) emit('close') }
onBeforeRouteLeave(() => !props.open || confirmClose())
const numeric = ['threshold', 'strictThreshold', 'conversationLockTtlHours'] as const
const limits = { threshold: [1, 1000], strictThreshold: [1, 1000], conversationLockTtlHours: [1, 720] } as const
const fieldRow: Record<(typeof numeric)[number], string> = { threshold: 'setting-gc-th', strictThreshold: 'setting-gc-sth', conversationLockTtlHours: 'setting-gc-lh' }
function validate(d: PromptGuardConfig) {
  const out: Record<string, string> = {}
  for (const key of numeric) if (!Number.isInteger(d[key]) || d[key] < limits[key][0] || d[key] > limits[key][1]) out[key] = t('console.guard.range', { min: limits[key][0], max: limits[key][1] })
  if (d.strictThreshold < d.threshold) out.strictThreshold = t('console.guard.strictThresholdError')
  return out
}
const errors = computed<Record<string, string>>(() => draft.value ? validate(draft.value) : {})
const number = (value: string) => value.trim() ? Number(value) : NaN
const COMPARE_FIELDS = ['enabled', 'mode', 'localAction', 'threshold', 'strictThreshold', 'strictTerminalEnabled', 'disabledRules', 'conversationLockEnabled', 'conversationLockTtlHours', 'learningEnabled'] as const
const compareLabels = computed(() => Object.fromEntries(COMPARE_FIELDS.filter(key => i18n.global.te('console.guard.fields.' + key)).map(key => [key, t('console.guard.fields.' + key)])))
// 对比表回传已没有待取舍的差异时，底栏只给一个完成按钮。
const resolved = ref(false)
const keptConfig = computed(() => baseline.value && draft.value && latest.value && mergeConfig(baseline.value.config, draft.value, latest.value.config))
function reconcile(keep: boolean) {
  if (busy.value || loading.value || !latest.value || !keptConfig.value) return
  // 使用最新版本即确认放弃草稿，直接关闭并刷新。
  if (!keep) { emit('saved'); emit('close'); return }
  draft.value = keptConfig.value
  baseline.value = clone(latest.value); latest.value = null; recheck.value = null
  error.value = ''
  if (!changed.value) { emit('saved'); emit('close'); return }
  return save(true)
}
// 防止合并两侧修改后意外启用阻断、会话限制或拒绝样本采集。
const relatedFields = [
  ['enabled', 'mode', 'localAction', 'threshold', 'strictThreshold', 'strictTerminalEnabled', 'disabledRules'],
  ['enabled', 'learningEnabled'],
  ['enabled', 'mode', 'conversationLockEnabled', 'conversationLockTtlHours'],
] as const
function canMerge(base: PromptGuardConfig, mine: PromptGuardConfig, remote: PromptGuardConfig, merged: PromptGuardConfig) {
  return relatedFields.every(fields => {
    const equal = (a: PromptGuardConfig, b: PromptGuardConfig) => fields.every(key => sameConfig(a[key], b[key]))
    return equal(base, mine) || equal(base, remote) || equal(mine, remote)
  }) && !Object.keys(validate(merged)).length
}
async function save(confirmed = false) {
  if (!draft.value || !baseline.value || busy.value || loading.value || blocked.value) return
  const invalid = numeric.find(key => errors.value[key])
  if (invalid) { void reveal(fieldRow[invalid], 'center'); return }
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; busy.value = true; error.value = ''
  try {
    const current = baseline.value, mine = clone(draft.value)
    const saved = await updateWithMerge({
      signal, current, confirmed, draft: mine, config: value => value.config,
      read: () => readSettings(signal, true),
      canMerge: (merged, remote) => sameConfig(mine, draft.value)
        && canMerge(current.config, mine, remote, merged),
      rebase: (version, merged) => {
        baseline.value = clone(version); draft.value = merged; latest.value = null
      },
      update: async (version, config) => {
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

function num(key: (typeof numeric)[number]) { return computed({ get: () => draft.value && Number.isFinite(draft.value[key]) ? String(draft.value[key]) : '', set: value => { draft.value![key] = number(value) } }) }
const threshold = num('threshold'), strictThreshold = num('strictThreshold'), lockHours = num('conversationLockTtlHours')
</script>
<template>
  <!-- 三张固定卡片自上而下排列，高度随内容，超出时由弹窗正文滚动。字段用设置行（与系统设置一致），
       依赖开关的字段置灰保留而不隐藏 -->
  <UDialog :open="open" :title="t('console.guard.config')" :description="recheck ? undefined : t('console.guard.v4726205c1d')" size="md" @close="close()">
    <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!draft" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <ReconcilePanel v-if="recheck" :notice="resolved ? undefined : t(recheck === 'versionConflict' ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice')" :loading="loading" :error="error" @retry="load(true)">
      <template v-if="latest && draft && baseline">
        <ConfigComparison v-model:resolved="resolved" keep-hint :baseline="baseline.config" :before="draft" :after="latest.config" :fields="COMPARE_FIELDS" :labels="compareLabels" caption="" />
      </template>
    </ReconcilePanel>
    <fieldset v-if="draft" v-show="!blocked" ref="body" class="gc" :disabled="busy || loading" :inert="busy || loading">
      <section id="gc-sec-runtime" class="gc__sec">
        <header class="gc__head"><h3>{{ t('console.guard.groups.runtime') }}</h3></header>
        <SettingList :bleed="false">
          <SettingRow id="gc-on" :label="t('console.guard.fields.enabled')" :description="t('console.guard.ve1e99329f5')"><USwitch v-model="draft!.enabled" :label="t('console.guard.fields.enabled')" /></SettingRow>
          <SettingRow id="gc-mode" :label="t('console.guard.fields.mode')" :description="draft!.mode === 'observe' ? t('console.guard.v919be86fa8') : t('console.guard.vcec3312ddf')" :class="{ 'is-warn': draft!.mode === 'observe' }"><USegmented v-model="draft!.mode" :options="[{ label: t('console.guard.mode.observe'), value: 'observe' }, { label: t('console.guard.mode.enforce'), value: 'enforce' }]" :aria-label="t('console.guard.fields.mode')" /></SettingRow>
        </SettingList>
      </section>
      <section id="gc-sec-local" class="gc__sec">
        <header class="gc__head"><h3>{{ t('console.guard.groups.local') }}</h3></header>
        <SettingList :bleed="false">
          <SettingRow id="gc-th" :label="t('console.guard.fields.threshold')" :description="errors.threshold || t('console.guard.vcc5c38e363')" :class="{ 'is-err': errors.threshold }"><UInput v-model="threshold" type="number" align="end" :aria-label="t('console.guard.fields.threshold')" mono /></SettingRow>
          <SettingRow id="gc-act" :label="t('console.guard.v94869cb540')" :description="t('console.guard.localActionHint')"><USegmented v-model="draft!.localAction" :options="[{ label: t('console.guard.v8ed524612f'), value: 'warn' }, { label: t('console.guard.profileColumns.blocked'), value: 'block' }]" :aria-label="t('console.guard.v94869cb540')" /></SettingRow>
          <SettingRow id="gc-strict" :label="t('console.guard.fields.strictTerminalEnabled')" :description="t('console.guard.vcd03660f2b')"><USwitch v-model="draft!.strictTerminalEnabled" :label="t('console.guard.fields.strictTerminalEnabled')" /></SettingRow>
          <SettingRow id="gc-sth" :label="t('console.guard.fields.strictThreshold')" :description="errors.strictThreshold || (draft!.strictTerminalEnabled ? t('console.guard.v2574baaeeb') : t('console.guard.v620a7ba114'))" :dimmed="!draft!.strictTerminalEnabled" :class="{ 'is-err': errors.strictThreshold }"><UInput v-model="strictThreshold" type="number" align="end" :disabled="!draft!.strictTerminalEnabled" :aria-label="t('console.guard.fields.strictThreshold')" mono /></SettingRow>
        </SettingList>
      </section>
      <section id="gc-sec-feedback" class="gc__sec">
        <header class="gc__head"><h3>{{ t('console.guard.groups.feedback') }}</h3><p>{{ t('console.guard.feedbackHint') }}</p></header>
        <SettingList :bleed="false">
          <SettingRow id="gc-lock" :label="t('console.guard.fields.conversationLockEnabled')" :description="lockPausing ? t('console.guard.v567ddbef1c') : t('console.guard.v7a78c7b9fe')" :class="{ 'is-warn': lockPausing }"><USwitch v-model="draft!.conversationLockEnabled" :label="t('console.guard.fields.conversationLockEnabled')" /></SettingRow>
          <SettingRow id="gc-lh" :label="t('console.guard.v3252ee16b3')" :description="errors.conversationLockTtlHours || t('console.guard.vbae9cf0407')" :dimmed="!draft!.conversationLockEnabled" :class="{ 'is-err': errors.conversationLockTtlHours }"><UInput v-model="lockHours" type="number" align="end" :unit="t('console.units.hours')" :disabled="!draft!.conversationLockEnabled" :aria-label="t('console.guard.v3252ee16b3')" mono /></SettingRow>
          <SettingRow id="gc-learn" :label="t('console.guard.v8891ea4fff')" :description="t('console.guard.v5c91f24dfd')"><USwitch v-model="draft!.learningEnabled" :label="t('console.guard.v8891ea4fff')" /></SettingRow>
        </SettingList>
      </section>
    </fieldset>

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
/* 固定卡片分区，外观与隐私规则步骤卡片一致；卡片内是并排设置行，行高比系统设置页紧凑 */
.gc { display: grid; gap: var(--space-3); min-width: 0; border: 0; padding: 0; margin: 0; --set-row-h: 56px; }
.gc__sec { border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); overflow: hidden; }
.gc__head { padding: var(--space-3) var(--pad-card); border-bottom: 1px solid var(--line); }
.gc__head h3 { margin: 0; font-size: var(--text-md); font-weight: 650; line-height: 1.4; color: var(--text); }
.gc__head p { margin: 2px 0 0; font-size: var(--fs-desc); color: var(--text-2); }
.gc__state { margin-right: auto; font-size: var(--text-sm); }
:deep(.sr.is-err p) { color: var(--danger); }
:deep(.sr.is-warn p) { color: var(--warn); }
</style>
