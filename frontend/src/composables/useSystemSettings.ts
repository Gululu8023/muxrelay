import { computed, inject, onMounted, onScopeDispose, provide, ref } from 'vue'
import type { InjectionKey } from 'vue'
import { getSettings, updateSettings } from '@/api/modules/settings/runtime'
import type { RuntimeSettings, UpdateSettings } from '@/api/modules/settings/runtime'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import { useToast } from './useToast'
import { useSavedSnapshot } from './usePageCache'

export const CARD_FIELDS = {
  rotation: ['rotationStrategy', 'smartScheduling', 'quotaResetWindowWeights'],
  concurrency: ['maxConcurrentPerAccount', 'maxAccountRotations', 'maxWaitingPerKey', 'keyQueueTimeoutSeconds', 'maxWaitingPerAccount', 'accountQueueTimeoutSeconds', 'maxRetryAfterSeconds', 'switchAccountOnQueueFailure', 'openaiGuardianReservedConcurrency'],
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
  rotation: 'runtime', concurrency: 'runtime', affinity: 'runtime', admission: 'runtime', codex: 'runtime', retention: 'runtime',
  identity: 'upstream', refresh: 'upstream', location: 'upstream', mapping: 'upstream',
}
export const cloneSettings = <T,>(value: T): T => JSON.parse(JSON.stringify(value))
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
function editable(value: RuntimeSettings): UpdateSettings {
  const { updatedAt: _date, updatedAtDisplay: _display, smartSchedulingDefaults: _smart, quotaResetWindowWeightsDefaults: _windows, ...fields } = cloneSettings(value)
  return fields
}
type SettingsState = ReturnType<typeof createSystemSettings>
const key: InjectionKey<SettingsState> = Symbol('system-settings')

export function createSystemSettings() {
  // 只缓存已保存配置；每次进入创建独立草稿，确认放弃的修改不会复活。
  const saved = useSavedSnapshot<RuntimeSettings>('settings.saved')
  const draft = ref<UpdateSettings | null>(saved.value ? editable(saved.value) : null), latest = ref<RuntimeSettings | null>(null)
  const loading = ref(false), saving = ref(false), blocked = ref(false), error = ref('')
  const invalidSections = ref<Record<string, boolean>>({}), openEditors = ref(0)
  const readonlyRevision = ref(0)
  const toast = useToast(), controller = new AbortController()
  const changedCards = computed(() => draft.value && saved.value ? (Object.keys(CARD_FIELDS) as SettingCardId[]).filter(card => CARD_FIELDS[card].some(field => !same(draft.value![field], saved.value![field]))) : [])
  const changed = computed(() => changedCards.value.length > 0 || Object.values(invalidSections.value).some(Boolean))
  const isCardChanged = (card: SettingCardId) => changedCards.value.includes(card)
  const sectionCount = (section: SettingSection) => changedCards.value.filter(card => CARD_SECTION[card] === section).length
  function apply(value: RuntimeSettings) { saved.value = cloneSettings(value); draft.value = editable(value); latest.value = null; blocked.value = false; invalidSections.value = {} }
  async function load(check = false) {
    if (loading.value || saving.value) return
    const signal = controller.signal; loading.value = true; error.value = ''
    try {
      const value = await getSettings({ signal, silent: true })
      if (!signal.aborted) {
        if (check || changed.value || openEditors.value) {
          if (check || value.configRevision !== saved.value?.configRevision) { latest.value = value; blocked.value = true }
        } else apply(value)
      }
    } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
    finally { if (!signal.aborted) loading.value = false }
  }
  function reset() { if (saved.value && !saving.value) { draft.value = editable(saved.value); invalidSections.value = {} } }
  function resetCard(card: SettingCardId) {
    if (!draft.value || !saved.value || saving.value) return
    for (const field of CARD_FIELDS[card]) Object.assign(draft.value, { [field]: cloneSettings(saved.value[field]) })
    delete invalidSections.value[card]
  }
  async function save() {
    if (!draft.value || saving.value || loading.value || blocked.value || openEditors.value) return
    if (Object.values(invalidSections.value).some(Boolean)) { error.value = t('console.settings.invalidFields'); return }
    // UI 中的空数字用 NaN 保留无效状态，不允许 JSON.stringify 将它悄悄变成 null。
    function finite(value: unknown): boolean { return typeof value === 'number' ? Number.isFinite(value) : value !== null && typeof value === 'object' ? Object.values(value).every(finite) : true }
    if (!finite(draft.value)) { error.value = t('console.settings.invalidFields'); return }
    const signal = controller.signal; saving.value = true; error.value = ''
    try {
      const value = await updateSettings(cloneSettings(draft.value), { signal, silent: true })
      if (!signal.aborted) { apply(value); toast.push(t('console.saved'), 'success') }
    } catch (cause) {
      if (!signal.aborted) {
        error.value = operationError(cause)
        // 超时/断连/5xx 不能证明未提交；核对新版本后才允许重发。
        blocked.value = !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status))
      }
    } finally { if (!signal.aborted) saving.value = false }
  }
  function reconcile(keep: boolean) {
    if (!latest.value || !draft.value || !saved.value) return
    if (keep) {
      const previous = saved.value, current = latest.value
      // 保留用户改过的字段，未改字段取最新值，避免核对后覆盖别人的无关变更。
      for (const fields of Object.values(CARD_FIELDS)) for (const field of fields)
        if (same(draft.value[field], previous[field])) Object.assign(draft.value, { [field]: cloneSettings(current[field]) })
      draft.value.configRevision = current.configRevision
      saved.value = cloneSettings(current); latest.value = null; blocked.value = false
    } else apply(latest.value)
    error.value = ''
  }
  onMounted(() => { void load() })
  onScopeDispose(() => controller.abort())
  const state = { draft, saved, latest, loading, saving, blocked, error, invalidSections, openEditors, changed, changedCards, isCardChanged, sectionCount, load, save, reset, resetCard, reconcile, readonlyRevision }
  provide(key, state)
  return state
}
export function useSystemSettings() {
  const state = inject(key)
  if (!state) throw new Error('System settings require the page provider')
  return { ...state, draft: computed(() => state.draft.value!) }
}
