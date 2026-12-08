import type { AccountQuotaWindow } from '@/api/modules/accounts'
import { t } from '@/i18n'

type WindowName = Pick<AccountQuotaWindow, 'windowSeconds' | 'windowLabelDisplay' | 'limitName'>

/**
 * 额度窗口的周期名，由前端按窗口时长与界面语言生成；后端展示名只有中文，且各 Provider 口径不一。
 * 5 小时与周、月窗口按 Codex 的容差区间归类；其他时长按整日/整小时/分钟命名；时长未知时沿用后端名称，不臆测周期。
 */
export function quotaPeriodLabel(window: WindowName): string {
  const seconds = window.windowSeconds
  if (seconds == null || seconds <= 0) return window.windowLabelDisplay
  if (seconds >= 17_100 && seconds <= 18_900) return t('console.quotaWindow.fiveHour')
  if (seconds >= 574_560 && seconds <= 635_040) return t('console.quotaWindow.weekly')
  if (seconds >= 2_419_200 && seconds <= 2_678_400) return t('console.quotaWindow.monthly')
  if (seconds % 86_400 === 0) return t('console.quotaWindow.days', { n: seconds / 86_400 })
  if (seconds % 3_600 === 0) return t('console.quotaWindow.hours', { n: seconds / 3_600 })
  return t('console.quotaWindow.minutes', { n: Math.ceil(seconds / 60) })
}

/**
 * 窗口短代码（如 5H、7D），不随界面语言变化，便于跨语言扫读；规则与 quotaPeriodLabel 一致，时长未知时为「—」。
 * 月窗口按天数显示（如 30D），避免与分钟（M）混淆。
 */
export function quotaWindowCode(window: Pick<AccountQuotaWindow, 'windowSeconds'>): string {
  const seconds = window.windowSeconds
  if (seconds == null || seconds <= 0) return '—'
  if (seconds >= 17_100 && seconds <= 18_900) return '5H'
  if (seconds >= 574_560 && seconds <= 635_040) return '7D'
  if (seconds % 86_400 === 0 || seconds >= 2_419_200) return `${Math.round(seconds / 86_400)}D`
  if (seconds % 3_600 === 0) return `${seconds / 3_600}H`
  return `${Math.ceil(seconds / 60)}M`
}

/** 完整窗口名：非核心额度桶（如模型专属周额度）带上游桶名前缀，例如「Sonnet · 周额度」 */
export function quotaWindowLabel(window: WindowName): string {
  const period = quotaPeriodLabel(window)
  return window.limitName ? `${window.limitName} · ${period}` : period
}
