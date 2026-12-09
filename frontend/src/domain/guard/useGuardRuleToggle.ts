import { onScopeDispose, ref } from 'vue'
import { getGuardSettings, saveGuardSettings } from '@/api/modules/guard'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import { getGuardRuleCatalog, useGuardState } from './state'

/**
 * 启用或停用单条规则：规则目录与审查详情的命中规则共用。
 * 保存前核对配置与规则目录版本；撤回规则必须重新发布，不能靠 disabledRules 恢复。
 * 版本已变或结果未知时置 needsCheck，须核对后再操作。
 */
export function useGuardRuleToggle(onSaved: () => void = () => {}) {
  const state = useGuardState(), toast = useToast()
  const busy = ref(false), error = ref(''), needsCheck = ref(false), controller = new AbortController()
  onScopeDispose(() => controller.abort())
  async function toggle(ruleId: string, enabled: boolean, expectedRevision: number, expectedRulesRevision: number) {
    if (busy.value || needsCheck.value) return
    const signal = controller.signal; busy.value = true; error.value = ''
    try {
      const [settings, catalog] = await Promise.all([getGuardSettings({ signal, silent: true }), getGuardRuleCatalog({ signal, silent: true })])
      if (signal.aborted) return
      if (settings.configRevision !== expectedRevision) { error.value = t('console.conflict'); needsCheck.value = true; return }
      if (catalog.configRevision !== expectedRevision || catalog.rulesRevision !== expectedRulesRevision || !catalog.items.some(rule => rule.id === ruleId)) { error.value = t('console.guard.ruleChanged'); needsCheck.value = true; return }
      const config = settings.config
      config.disabledRules = enabled ? config.disabledRules.filter(id => id !== ruleId) : [...new Set([...config.disabledRules, ruleId])]
      await saveGuardSettings({ configRevision: expectedRevision, config }, { signal, silent: true })
      if (!signal.aborted) { toast.push(t('console.saved'), 'success'); state.refresh(); onSaved() }
    } catch (cause) { if (!signal.aborted) { error.value = operationError(cause); needsCheck.value = true } }
    finally { if (!signal.aborted) busy.value = false }
  }
  return { busy, error, needsCheck, toggle }
}
