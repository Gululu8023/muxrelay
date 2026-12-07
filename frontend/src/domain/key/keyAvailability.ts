import type { ApiKey } from '@/api/modules/keys'
import { formatDate, t } from '@/i18n'
/** 准入和恢复时间由服务端预算合同决定；前端仅翻译状态，不用浮点金额重算。 */
export function keyAvailability(key: Pick<ApiKey, 'availability'>) {
  const state = key.availability
  return { kind: state.kind, tone: state.kind === 'ok' ? 'ok' as const : state.kind === 'limited' ? 'warn' as const : 'neutral' as const,
    label: t(state.kind === 'ok' ? 'console.key.callable' : 'console.key.availability.' + state.kind),
    reason: state.reasons.map(reason => t('console.key.availability.limitReasons.' + reason)).join(' · '),
    recover: state.kind !== 'limited' ? '' : state.resumesAt ? t('console.key.availability.recovery', { at: formatDate(state.resumesAt) }) : t('console.key.availability.manualRecovery'),
  }
}
