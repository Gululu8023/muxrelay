import type { StatDelta } from './StatTile.vue'
import { formatNumber, t } from '@/i18n'

/** 趋势方向与好坏独立；未知覆盖或前期为零时不显示箭头。 */
export function statDelta(value: number | null | undefined, unit: '%' | 'pt', better: 'up' | 'down' | 'neutral'): StatDelta | null {
  if (value == null) return null
  const dir = value > 0 ? 'up' : value < 0 ? 'down' : 'flat'
  return { dir, text: formatNumber(Math.round(Math.abs(value) * 10) / 10) + unit,
    tone: dir === 'flat' || better === 'neutral' ? 'neutral' : dir === better ? 'ok' : 'danger',
    hint: t('console.dashboard.previousPeriod'),
  }
}
