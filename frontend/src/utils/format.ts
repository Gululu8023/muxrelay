import { i18n, t } from '@/i18n'
import { deploymentDateTime } from './time'

/** 展示格式化。输入可能为 null 的值由调用方决定是否显示 —，这里只处理有值的情况。 */

export function fmtCompact(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)}B`
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`
  if (n >= 1e3) return `${(n / 1e3).toFixed(1)}K`
  return String(Math.round(n))
}
export const fmtInt = (n: number) => new Intl.NumberFormat(i18n.global.locale.value).format(n)

export function fmtMs(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${Math.round(ms)}ms`
}

export function fmtPercent(n: number, digits = 1): string {
  return `${n.toFixed(digits)}%`
}

export function fmtClock(ts: number): string {
  return deploymentDateTime(ts)?.slice(11) ?? '—'
}

/** 部署时区的 YYYY-MM-DD HH:mm:ss，列表与弹窗统一使用，配合等宽字体（.mono）对齐。 */
export function fmtDateTime(ts: number | null | undefined): string | null {
  if (ts == null) return null
  return deploymentDateTime(ts)
}

/** 较长的等待时间换算为人能读的单位：不足 1 分钟按秒，不足 1 小时按分钟，其余为“约 H 小时 M 分”。 */
export function fmtDurationLong(ms: number): string {
  if (ms < 60_000) return t('console.durations.seconds', { n: Math.max(1, Math.ceil(ms / 1000)) })
  const minutes = Math.round(ms / 60_000)
  if (minutes < 60) return t('console.durations.minutes', { n: minutes })
  return minutes % 60 ? t('console.durations.hoursMinutes', { h: Math.floor(minutes / 60), m: minutes % 60 }) : t('console.durations.hours', { h: minutes / 60 })
}

export function fmtRelative(ts: number | null, now = Date.now()): string | null {
  if (ts == null) return null
  const seconds = Math.round((ts - now) / 1000), magnitude = Math.abs(seconds)
  const unit = magnitude < 60 ? 'second' : magnitude < 3600 ? 'minute' : magnitude < 86400 ? 'hour' : 'day'
  const divisor = { second: 1, minute: 60, hour: 3600, day: 86400 }[unit]
  return new Intl.RelativeTimeFormat(i18n.global.locale.value, { numeric: 'always' }).format(Math.trunc(seconds / divisor), unit)
}

export function fmtResetIn(min: number | null): string | null {
  if (min == null) return null
  const unit = min < 60 ? 'minute' : min < 1440 ? 'hour' : 'day'
  const count = Math.floor(min / (unit === 'minute' ? 1 : unit === 'hour' ? 60 : 1440))
  const when = new Intl.RelativeTimeFormat(i18n.global.locale.value, { numeric: 'always' }).format(count, unit)
  return t('console.resetsRelative', { when })
}
