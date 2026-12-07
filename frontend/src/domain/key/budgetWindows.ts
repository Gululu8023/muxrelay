import type { ApiKey } from '@/api/modules/keys'
import { t } from '@/i18n'

// 金额保持十进制文本；只将有界的百分比转换为 Number 供进度条绘制。
function percent(used: string, limit: string) {
  const scale = Math.max(used.split('.')[1]?.length ?? 0, limit.split('.')[1]?.length ?? 0)
  const units = (value: string) => { const [whole, fraction = ''] = value.split('.'); return BigInt(whole! + fraction.padEnd(scale, '0')) }
  const total = units(limit)
  return total === 0n ? null : Number((units(used) * 10000n / total) > 10000n ? 10000n : units(used) * 10000n / total) / 100
}
export function keyBudgetWindows(keyItem: Pick<ApiKey, 'dailyUsedUsd' | 'dailyLimitUsd' | 'dailyResetsAt' | 'dailyWindowExplicit' | 'weeklyWindowExplicit' | 'weeklyUsedUsd' | 'weeklyLimitUsd' | 'weeklyResetsAt'>) {
  return [
  { label: t('console.key.daily'), shortLabel: t('console.key.dailyShort'), used: keyItem.dailyUsedUsd, limit: keyItem.dailyLimitUsd, reset: keyItem.dailyResetsAt, explicit: keyItem.dailyWindowExplicit },
  { label: t('console.key.weekly'), shortLabel: t('console.key.weeklyShort'), used: keyItem.weeklyUsedUsd, limit: keyItem.weeklyLimitUsd, reset: keyItem.weeklyResetsAt, explicit: keyItem.weeklyWindowExplicit },
].map(item => {
  const scale = Math.max(item.used.split('.')[1]?.length ?? 0, item.limit.split('.')[1]?.length ?? 0)
  const units = (value: string) => { const [whole, fraction = ''] = value.split('.'); return BigInt(whole! + fraction.padEnd(scale, '0')) }
  const remaining = units(item.limit) - units(item.used)
  const digits = (remaining > 0n ? remaining : 0n).toString().padStart(scale + 1, '0')
  return { ...item, percent: percent(item.used, item.limit), remaining: scale ? digits.slice(0, -scale) + '.' + digits.slice(-scale) : digits }
})
}
