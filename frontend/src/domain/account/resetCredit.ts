import type { AccountResetCredit } from '@/api/modules/accounts/reset-credits'
import type { Tone } from '@/ui'
import { t } from '@/i18n'

// 只翻译含义已确认的上游值，其余保留原文，不猜测语义。
const TITLES: Record<string, string> = { 'Full reset': 'console.account.creditTitles.fullReset' }
const SCOPES: Record<string, string> = {
  five_hour: 'console.quotaWindow.fiveHour',
  seven_day: 'console.quotaWindow.weekly',
}
const RESULTS = ['reset', 'already_redeemed', 'nothing_to_reset', 'pending', 'expired_unknown', 'discovery_failed', 'not_redeemed', 'weekly_quota_above_threshold', 'weekly_quota_unavailable', 'awaiting_weekly_recovery']
const STATES: Record<string, Tone> = { expired: 'neutral', depleted: 'neutral', scheduled: 'info', paused: 'warn' }

export function creditResultText(code: string) {
  return RESULTS.includes(code) ? t('console.account.creditResults.' + code) : t('console.account.creditResultOther', { code })
}

export function creditTitle(credit: AccountResetCredit) {
  const key = credit.title ? TITLES[credit.title] : undefined
  return key ? t(key) : credit.title || credit.id
}

/** 只列出含义已确认的范围，其余只计数，原文放在悬停说明里。 */
export function creditScope(credit: AccountResetCredit) {
  const known = credit.clears.filter(scope => SCOPES[scope]), other = credit.clears.filter(scope => !SCOPES[scope])
  const names = known.map(scope => t(SCOPES[scope]!))
  if (other.length) names.push(t('console.account.creditScopeMore', { count: other.length }))
  return { text: names.join(' · '), title: other.join(', ') || undefined }
}

const expired = (credit: AccountResetCredit) => !!credit.expiresAt && Date.parse(credit.expiresAt) <= Date.now()
export const canUseCredit = (credit: AccountResetCredit) => credit.canConsume && !expired(credit)

/** 可用是常态，不加标签；不可用时只给一个最具体的说法。 */
export function creditBadge(credit: AccountResetCredit): { label: string, tone: Tone } | null {
  const { status } = credit
  if (!status || (status === 'available' && canUseCredit(credit))) return null
  const state = (key: string) => t('console.account.creditStates.' + key)
  if (STATES[status]) return { label: state(status), tone: STATES[status] }
  if (status === 'available') {
    if (expired(credit)) return { label: state('expired'), tone: 'neutral' }
    return { label: t(credit.usableNow == null ? 'console.account.creditUsabilityUnknown' : 'console.account.creditNotUsable'), tone: 'warn' }
  }
  if (status === 'ineligible' || status === 'eligibility_unknown') return { label: state(status), tone: 'warn' }
  return { label: status, tone: 'neutral' }
}
