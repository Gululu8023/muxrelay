import { computed, inject, nextTick, onMounted, onScopeDispose, provide, ref } from 'vue'
import type { InjectionKey } from 'vue'
import { getSettings, updateSettings } from '@/api/modules/settings/runtime'
import type { RuntimeSettings, UpdateSettings } from '@/api/modules/settings/runtime'
import { ApiError } from '@/api/request'
import { effectiveProfiles, identityProviders, profileConflict, retainCustomDraft } from '@/domain/key/profileMerge'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import { useToast } from './useToast'
import { useSavedSnapshot } from './usePageCache'

export const CARD_FIELDS = {
  rotation: ['rotationStrategy', 'smartScheduling', 'quotaResetWindowWeights'],
  concurrency: ['maxConcurrentPerAccount', 'maxAccountRotations', 'maxWaitingPerKey', 'keyQueueTimeoutSeconds', 'maxWaitingPerAccount', 'accountQueueTimeoutSeconds', 'maxRetryAfterSeconds', 'switchAccountOnQueueFailure', 'openaiGuardianReservedConcurrency'],
  qualityCheck: ['qualityCheckFirstResponseTimeoutSeconds', 'qualityCheckIdleTimeoutSeconds'],
  affinity: ['openaiAccountAffinity', 'openaiSessionAffinityTtlHours', 'anthropicAccountAffinity', 'anthropicSessionAffinityTtlHours'],
  admission: ['responsesMaxDecompressedBodyBytes', 'minCodexDesktopVersion', 'minCodexCliVersion', 'minClaudeCodeVersion'],
  codex: ['accountWarmupEnabled', 'accountWarmupCron', 'accountWarmupModel', 'anthropicAccountWarmupEnabled', 'anthropicAccountWarmupCron', 'anthropicAccountWarmupModel', 'resetCreditOnLowWeeklyQuota', 'resetCreditLeadMinutes', 'resetCreditMaxWeeklyRemainingPercent'],
  retention: ['usageRetentionDays', 'opsEventRetentionDays', 'auditRetentionDays'],
  identity: ['providerRequestProfiles'],
  refresh: ['refreshMarginSeconds', 'refreshConcurrency'],
  location: ['requestLocationEnabled', 'requestLocation'],
  mapping: ['modelMappings', 'anthropicModelMappings'],
} as const satisfies Record<string, readonly (keyof UpdateSettings)[]>
export type SettingCardId = keyof typeof CARD_FIELDS
export type SettingSection = 'runtime' | 'upstream'
export const CARD_SECTION: Record<SettingCardId, SettingSection> = {
  rotation: 'runtime', concurrency: 'runtime', qualityCheck: 'runtime', affinity: 'runtime', admission: 'runtime', codex: 'runtime', retention: 'runtime',
  identity: 'upstream', refresh: 'upstream', location: 'upstream', mapping: 'upstream',
}
export const cloneSettings = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
function editable(value: RuntimeSettings): UpdateSettings {
  const { updatedAt: _date, updatedAtDisplay: _display, smartSchedulingDefaults: _smart, quotaResetWindowWeightsDefaults: _windows, ...fields } = cloneSettings(value)
  return fields
}
// configRevision 是整个控制面的写入前提，不能作为业务字段参与三方合并。
function comparison({ configRevision: _revision, ...value }: UpdateSettings) {
  return { ...value, providerRequestProfiles: effectiveProfiles(value.providerRequestProfiles) }
}
type SettingsFields = ReturnType<typeof comparison>
// 映射按来源模型合并。不能跨两个版本拼出新的解析链，也不能因一端删除映射而改变另一端的目标。
function safeMappings(merged: Record<string, string>, mine: Record<string, string>, remote: Record<string, string>) {
  if (sameConfig(merged, remote)) return true
  const sources = Object.keys(merged)
  if (sources.length > 512) return false
  return sources.every(source => {
    const seen = new Set<string>()
    let local = true, latest = true, model = source
    while (Object.hasOwn(merged, model)) {
      if (seen.has(model)) return false
      seen.add(model)
      const next = merged[model]!
      local &&= mine[model] === next
      latest &&= remote[model] === next
      model = next
    }
    return (local && !Object.hasOwn(mine, model)) || (latest && !Object.hasOwn(remote, model))
  })
}
function safeSettings(merged: SettingsFields, mine: SettingsFields, remote: SettingsFields) {
  // 开关和配套参数须完整来自同一侧，避免意外启用另一侧的计划或位置。
  const linked: readonly (readonly (keyof SettingsFields)[])[] = [
    CARD_FIELDS.location,
    ['accountWarmupEnabled', 'accountWarmupCron', 'accountWarmupModel'],
    ['anthropicAccountWarmupEnabled', 'anthropicAccountWarmupCron', 'anthropicAccountWarmupModel'],
    ['resetCreditOnLowWeeklyQuota', 'resetCreditLeadMinutes', 'resetCreditMaxWeeklyRemainingPercent'],
    ['maxWaitingPerKey', 'keyQueueTimeoutSeconds'],
    ['maxWaitingPerAccount', 'accountQueueTimeoutSeconds', 'switchAccountOnQueueFailure'],
    ['openaiAccountAffinity', 'openaiSessionAffinityTtlHours'],
    ['anthropicAccountAffinity', 'anthropicSessionAffinityTtlHours'],
  ]
  if (linked.some(fields => ![mine, remote].some(side => fields.every(field => sameConfig(merged[field], side[field]))))) return false
  if (mine.rotationStrategy !== remote.rotationStrategy) {
    const side = merged.rotationStrategy === mine.rotationStrategy ? mine : remote
    if (merged.rotationStrategy === 'smart' && !sameConfig(merged.smartScheduling, side.smartScheduling)) return false
    if (merged.rotationStrategy === 'quota_reset_priority' && !sameConfig(merged.quotaResetWindowWeights, side.quotaResetWindowWeights)) return false
  }
  // 两边分别清零不同权重后，合并出的智能调度仍须至少有一个正系数。
  const { resetWindowWeights: _windows, ...weights } = merged.smartScheduling
  return (sameConfig(merged.smartScheduling, remote.smartScheduling) || Object.values(weights).some(weight => weight > 0))
    && CARD_FIELDS.mapping.every(field => safeMappings(merged[field], mine[field], remote[field]))
}
type SettingsState = ReturnType<typeof createSystemSettings>
const key: InjectionKey<SettingsState> = Symbol('system-settings')

export function createSystemSettings() {
  // 只缓存已保存配置；每次进入创建独立草稿，确认放弃的修改不会复活。
  const saved = useSavedSnapshot<RuntimeSettings>('settings.saved')
  const draft = ref<UpdateSettings | null>(saved.value ? editable(saved.value) : null), latest = ref<RuntimeSettings | null>(null)
  const loading = ref(false), saving = ref(false), error = ref('')
  const issue = ref<'conflict' | 'unknown' | null>(null), blocked = computed(() => issue.value !== null)
  const invalidSections = ref<Record<string, boolean>>({}), openEditors = ref(0)
  const readonlyRevision = ref(0)
  const toast = useToast(), controller = new AbortController()
  const original = computed(() => saved.value && comparison(editable(saved.value)))
  const pending = computed(() => draft.value && comparison(draft.value))
  const current = computed(() => latest.value && comparison(editable(latest.value)))
  const changedCards = computed(() => pending.value && original.value ? (Object.keys(CARD_FIELDS) as SettingCardId[]).filter(card => CARD_FIELDS[card].some(field => !sameConfig(pending.value![field], original.value![field]))) : [])
  const changed = computed(() => changedCards.value.length > 0 || Object.values(invalidSections.value).some(Boolean))
  const isCardChanged = (card: SettingCardId) => changedCards.value.includes(card)
  const sectionCount = (section: SettingSection) => changedCards.value.filter(card => CARD_SECTION[card] === section).length
  function apply(value: RuntimeSettings, next = editable(value)) {
    // 版本状态来自已保存身份的独立查询，保存或采纳远端配置后需要同步刷新。
    if (saved.value && !sameConfig(saved.value.providerRequestProfiles, value.providerRequestProfiles)) readonlyRevision.value++
    invalidSections.value = {}; saved.value = cloneSettings(value); draft.value = next; latest.value = null; issue.value = null
  }
  async function load(check = false) {
    if (loading.value || saving.value) return
    return read(check)
  }
  async function read(check: boolean) {
    const signal = controller.signal; loading.value = true; error.value = ''
    if (check) latest.value = null
    try {
      const value = await getSettings({ signal, silent: true })
      if (signal.aborted) return
      // 保存中的核对先只读详情，确定需要人工取舍时再显示冲突面板。
      if (check) latest.value = value
      else if (changed.value || openEditors.value) {
        if (value.configRevision !== saved.value?.configRevision) { latest.value = value; issue.value = 'conflict' }
      } else apply(value)
      return value
    } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
    finally { if (!signal.aborted) loading.value = false }
  }
  function reset() { if (saved.value && !saving.value && !blocked.value) { draft.value = editable(saved.value); invalidSections.value = {} } }
  function resetCard(card: SettingCardId) {
    if (!draft.value || !saved.value || saving.value || blocked.value) return
    for (const field of CARD_FIELDS[card]) Object.assign(draft.value, { [field]: cloneSettings(saved.value[field]) })
    delete invalidSections.value[card]
  }
  function validDraft() {
    // UI 中的空数字用 NaN 保留无效状态，不允许 JSON.stringify 将它悄悄变成 null。
    function finite(value: unknown): boolean { return typeof value === 'number' ? Number.isFinite(value) : value !== null && typeof value === 'object' ? Object.values(value).every(finite) : true }
    return !Object.values(invalidSections.value).some(Boolean) && finite(draft.value)
  }
  async function save(confirmed = false) {
    if (controller.signal.aborted || !draft.value || !saved.value || saving.value || loading.value || blocked.value || openEditors.value || !changed.value) return
    if (!validDraft()) { error.value = t('console.settings.invalidFields'); return }
    const signal = controller.signal; saving.value = true; error.value = ''
    try {
      const submitted = cloneSettings(comparison(draft.value))
      const complete = await updateWithMerge({
        signal, confirmed, current: saved.value, draft: submitted, config: value => comparison(editable(value)), atomicFields,
        read: () => read(true), rebase,
        canMerge: (merged, remote) => !openEditors.value && !Object.values(invalidSections.value).some(Boolean)
          && sameConfig(submitted, pending.value) && safeSettings(merged, submitted, remote),
        update: async (version, values) => {
          const providerRequestProfiles = effectiveProfiles(values.providerRequestProfiles, version.providerRequestProfiles)
          const value = await updateSettings(cloneSettings({ ...values, configRevision: version.configRevision, providerRequestProfiles }), { signal, silent: true })
          if (!signal.aborted) apply(value)
        },
      })
      if (signal.aborted) return
      if (!complete) { issue.value = 'conflict'; return }
      // 最新值已满足本次修改时不会再写入，直接采纳回读版本。
      if (latest.value) apply(latest.value)
      toast.push(t('console.saved'), 'success')
    } catch (cause) {
      if (!signal.aborted && !(cause instanceof ApiError && cause.kind === 'cancelled')) {
        // 超时/断连/5xx 不能证明未提交；核对新版本后才允许重发。
        if (cause instanceof ApiError && cause.status === 409) issue.value = 'conflict'
        else if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408) error.value = operationError(cause)
        else issue.value = 'unknown'
        if (issue.value) await read(true)
      }
    } finally { if (!signal.aborted) saving.value = false }
  }
  const atomicFields = identityProviders.map(provider => 'providerRequestProfiles.' + provider)
  const identityConflict = computed(() => identityProviders.some(provider => profileConflict(
    original.value?.providerRequestProfiles[provider], pending.value?.providerRequestProfiles[provider], current.value?.providerRequestProfiles[provider])))
  function rebase(version: RuntimeSettings, fields: SettingsFields) {
    const next = { ...cloneSettings(fields), configRevision: version.configRevision }
    retainCustomDraft(next.providerRequestProfiles.openai, draft.value?.providerRequestProfiles.openai)
    apply(version, next)
  }
  async function reconcile(keep: boolean) {
    if (controller.signal.aborted || !latest.value || !pending.value || !original.value || !current.value || saving.value || loading.value || openEditors.value) return
    error.value = ''
    if (!keep) { apply(latest.value); return }
    // 无效的映射行只在编辑器中，替换草稿会丢失这些输入，先交回表单修正。
    if (!validDraft()) { latest.value = null; issue.value = null; error.value = t('console.settings.invalidFields'); return }
    // 整份替换的命令也要按嵌套字段和模型名合并，未改的映射（包括远端删除）沿用最新版本。
    rebase(latest.value, mergeConfig(original.value, pending.value, current.value, atomicFields))
    // 合并后权重等关联字段可能不再合法，等各分区更新校验结果后再提交确认过的版本。
    await nextTick()
    await save(true)
  }
  onMounted(() => { void load() })
  onScopeDispose(() => controller.abort())
  const state = { draft, saved, latest, loading, saving, blocked, issue, error, invalidSections, openEditors, changed, changedCards, isCardChanged, sectionCount, load, save, reset, resetCard, reconcile, original, pending, current, identityConflict, atomicFields, readonlyRevision }
  provide(key, state)
  return state
}
export function useSystemSettings() {
  const state = inject(key)
  if (!state) throw new Error('System settings require the page provider')
  return { ...state, draft: computed(() => state.draft.value!) }
}
