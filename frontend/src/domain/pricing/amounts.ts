import type { PriceBand } from '@/api/modules/pricing'
export const priceBands: PriceBand[] = ['standard', 'fast', 'ultrafast', 'flex', 'long_standard', 'long_fast', 'long_ultrafast', 'long_flex', 'image']
export const priceFields = ['input', 'output', 'cacheRead', 'cacheWrite'] as const
/** 输入保留十进制文本；只把有界倍率转成整数基点，单价不经过浮点数。 */
export function scaledDecimal(value: string, max: bigint): bigint | null {
  const parts = /^(\d+)(?:\.(\d{1,4}))?$/.exec(value)
  if (!parts) return null
  const scaled = BigInt(parts[1]!) * 10000n + BigInt((parts[2] ?? '').padEnd(4, '0'))
  return scaled <= max ? scaled : null
}
export const multiplierBps = (value: string) => { const scaled = scaledDecimal(value, 1000000n); return scaled === null ? null : Number(scaled) }
/** 基点倍率按整数换算成十进制文本，保留全部 4 位有效小数并去掉末尾 0；通用数字格式默认只留 3 位，会把 1.0001 显示成 1。 */
export function formatMultiplier(bps: number) {
  const fraction = String(bps % 10000).padStart(4, '0').replace(/0+$/, '')
  return String(Math.trunc(bps / 10000)) + (fraction ? '.' + fraction : '')
}
