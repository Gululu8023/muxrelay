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
