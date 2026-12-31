import { createI18n } from 'vue-i18n'
import { watch } from 'vue'
import { deploymentDateTime } from '@/utils/time'
import zhCommon from './zh-CN/common.json'
import enCommon from './en/common.json'
import zhConsole from './zh-CN/console.json'
import enConsole from './en/console.json'
import zhMaintenance from './zh-CN/maintenance.json'
import enMaintenance from './en/maintenance.json'
import zhQuality from './zh-CN/quality.json'
import enQuality from './en/quality.json'

export type Locale = 'zh-CN' | 'en'
const saved = localStorage.getItem('muxrelay-console-locale')
export const i18n = createI18n({
  legacy: false,
  locale: saved === 'en' ? 'en' : 'zh-CN',
  fallbackLocale: 'zh-CN',
  messages: { 'zh-CN': { ...zhCommon, ...zhConsole, ...zhMaintenance, ...zhQuality }, en: { ...enCommon, ...enConsole, ...enMaintenance, ...enQuality } },
})
export const t = (key: string, values: Record<string, string | number> = {}) => i18n.global.t(key, values)
export function setLocale(value: Locale) { i18n.global.locale.value = value }
watch(i18n.global.locale, (locale) => {
  localStorage.setItem('muxrelay-console-locale', locale)
  document.documentElement.lang = locale
}, { immediate: true })
/** 全站统一的部署时区时间：YYYY-MM-DD HH:mm:ss，两位补零、与语言无关，配合等宽字体（.mono）对齐；与 fmtDateTime 同一格式。 */
export function formatDate(value: string | number | null) {
  return (value === null ? null : deploymentDateTime(value)) ?? t('common.values.unknown')
}
export function formatNumber(value: number) {
  return new Intl.NumberFormat(i18n.global.locale.value).format(value)
}

/** 列表金额保留两位小数（小于一美分用四位）；详情用 exact 保留账本精度。
 * 只对展示文本做十进制舍入，不把金额转为 Number，也不改变用于计费和额度比较的原值。
 */
export function formatMoney(value: string | null, currency: string, digits?: number | 'exact' | 'request') {
  if (value === null) return t('common.values.unknown')
  const negative = value.startsWith('-')
  const [integer, fraction = ''] = (negative ? value.slice(1) : value).split('.')
  const tiny = BigInt(integer!) === 0n && /^00/.test(fraction) && /[1-9]/.test(fraction)
  // 请求费用展示：零不带小数，常规费用四位，小额费用三位有效数字。
  const zero = BigInt(integer!) === 0n && !/[1-9]/.test(fraction)
  if (digits === 'request' && tiny && fraction.search(/[1-9]/) >= 6) {
    const first = fraction.search(/[1-9]/)
    let coefficient = BigInt(fraction.slice(first, first + 3).padEnd(3, '0'))
    if (Number(fraction[first + 3] ?? '0') >= 5) coefficient += 1n
    const exponent = first + 1 - (coefficient === 1000n ? 1 : 0)
    const significant = (coefficient === 1000n ? '100' : coefficient.toString()).replace(/0+$/, '')
    const scientific = significant[0]! + (significant.length > 1 ? '.' + significant.slice(1) : '') + 'e-' + exponent
    return new Intl.NumberFormat(i18n.global.locale.value, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', maximumFractionDigits: 0 }).formatToParts(negative ? -0 : 0).map(part => part.type === 'integer' ? scientific : part.value).join('')
  }
  const places = digits === 'exact' ? fraction.length : digits === 'request' ? zero ? 0 : tiny ? fraction.search(/[1-9]/) + 3 : 4 : digits ?? (tiny ? 4 : 2)
  let units = BigInt(integer! + fraction.padEnd(places, '0').slice(0, places))
  if (digits !== 'exact' && Number(fraction[places] ?? '0') >= 5) units += 1n
  const padded = units.toString().padStart(places + 1, '0')
  const whole = BigInt(places ? padded.slice(0, -places) : padded)
  const signed = negative ? whole === 0n ? -0 : -whole : whole
  const decimals = places ? (digits === 'request' && tiny ? padded.slice(-places).replace(/0+$/, '') : padded.slice(-places)) : ''
  const formatter = new Intl.NumberFormat(i18n.global.locale.value, {
    style: 'currency', currency, currencyDisplay: 'narrowSymbol',
    minimumFractionDigits: decimals ? 1 : 0, maximumFractionDigits: decimals ? 1 : 0,
  })
  return formatter.formatToParts(signed).map(part => part.type === 'fraction' ? decimals : part.value).join('')
}

export function formatUsd(value: string | null, digits?: number | 'exact' | 'request') { return formatMoney(value, 'USD', digits) }
