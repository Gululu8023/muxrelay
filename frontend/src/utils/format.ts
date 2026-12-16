import { i18n, t } from '@/i18n'
import { deploymentDateTime } from './time'

/** 展示格式化。输入可能为 null 的值由调用方决定是否显示 —，这里只处理有值的情况。 */

/**
 * 大数缩写（K / M / B，保留 1 位小数并去掉末尾 .0），用于浏览场景；需要核对的精确值用 fmtInt / formatNumber。
 * 按舍入后的值选单位：999,950 显示为 1M 而不是 1000.0K。负数保留符号。
 */
export function fmtCompact(n: number): string {
  const sign = n < 0 ? '-' : '', abs = Math.abs(n)
  let text = String(Math.round(abs)), carry = Math.round(abs) >= 1e3
  // 从小单位往上：当前单位舍入后达到 1000 才进位到下一级
  for (const [size, unit] of [[1e3, 'K'], [1e6, 'M'], [1e9, 'B']] as const) {
    if (!carry) break
    const scaled = Math.round(abs / size * 10) / 10
    text = String(scaled) + unit; carry = scaled >= 1e3
  }
  return sign + text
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

/** 冲突核对里的最新版本更新时间：部署时区当天只显示 HH:mm，其他日期显示 MM-DD HH:mm。 */
export function fmtUpdated(value: string): string {
  const time = deploymentDateTime(value), today = deploymentDateTime(Date.now())
  if (!time) return '—'
  return today && time.slice(0, 10) === today.slice(0, 10) ? time.slice(11, 16) : time.slice(5, 16)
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
