import type { KeyBudget } from '@/api/modules/keys'
import { formatDate, t } from '@/i18n'

// 金额保持十进制文本；只将有界的百分比转换为 Number 供进度条绘制。
function spending(used: string, limit: string) {
  const scale = Math.max(used.split('.')[1]?.length ?? 0, limit.split('.')[1]?.length ?? 0)
  const units = (value: string) => {
    const [whole, fraction = ''] = value.split('.')
    return BigInt(whole! + fraction.padEnd(scale, '0'))
  }
  const total = units(limit)
  const spent = units(used)
  const remaining = total - spent
  const digits = (remaining > 0n ? remaining : 0n).toString().padStart(scale + 1, '0')
  return {
    used,
    limit,
    percent: total === 0n ? null : spent >= total ? 100 : Number(spent * 10000n / total) / 100,
    remaining: scale ? digits.slice(0, -scale) + '.' + digits.slice(-scale) : digits,
  }
}

export function keyBudgetWindows(key: KeyBudget) {
  const reset = (at: string | null, explicit = false) => at
    ? t(explicit ? 'console.key.quotaDetails.windowExpires' : 'console.key.resetsAt', { at: formatDate(at) })
    : t('console.key.windowNotOpened')
  return [
    {
      period: 'daily', label: t('console.key.daily'), shortLabel: t('console.key.today'),
      ...spending(key.dailyUsedUsd, key.dailyLimitUsd),
      timing: reset(key.dailyResetsAt),
    },
    {
      period: 'weekly', label: t('console.key.weekly'), shortLabel: t('console.key.weeklyShort'),
      ...spending(key.weeklyUsedUsd, key.weeklyLimitUsd),
      timing: reset(key.weeklyResetsAt, key.weeklyWindowExplicit),
    },
    {
      period: 'thirtyDay', label: t('console.key.thirtyDay'), shortLabel: t('console.key.thirtyDayShort'),
      ...spending(key.thirtyDayUsedUsd, key.thirtyDayLimitUsd),
      timing: reset(key.thirtyDayResetsAt),
    },
    {
      period: 'lifetime', label: t('console.key.lifetime'), shortLabel: t('console.key.lifetimeShort'),
      ...spending(key.lifetimeUsedUsd, key.lifetimeLimitUsd),
      timing: key.lifetimeStartedAt
        ? t('console.key.lifetimeSince', { at: formatDate(key.lifetimeStartedAt) })
        : t('console.key.neverResets'),
    },
  ] as const
}
