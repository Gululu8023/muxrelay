/**
 * 取色类：套餐等分类标签只从业务 UI 库的 6 个预设色相里选，颜色值在 styles/tokens.css 的 .tint-* 中。
 * 色相数量刻意收敛：同屏色相越多，列表越"跳"。
 */
export const TINTS = ['blue', 'cyan', 'green', 'orange', 'purple', 'red'] as const
export type Tint = typeof TINTS[number]

/** 预设色相的中心角度，用于把任意十六进制色（如分组自定义色）归到最近的预设 */
const CENTER: Record<Tint, number> = { red: 355, orange: 35, green: 105, cyan: 180, blue: 215, purple: 280 }

export function hueOfHex(hex: string): number | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex)
  if (!m)
    return null
  const n = Number.parseInt(m[1]!, 16)
  const r = (n >> 16) / 255
  const g = ((n >> 8) & 255) / 255
  const b = (n & 255) / 255
  const max = Math.max(r, g, b)
  const d = max - Math.min(r, g, b)
  if (d < 0.08)
    return null // 近灰：不取色相
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4
  return (h * 60 + 360) % 360
}

/** 十六进制色归到最近的预设色相；近灰色返回 null（调用方用中性样式） */
export function tintOfHex(hex: string): Tint | null {
  const h = hueOfHex(hex)
  if (h == null)
    return null
  let best: Tint = 'blue'
  let bd = 999
  for (const t of TINTS) {
    const d = Math.min(Math.abs(h - CENTER[t]), 360 - Math.abs(h - CENTER[t]))
    if (d < bd) { bd = d, best = t }
  }
  return best
}

/** 字符串稳定哈希选一个预设色相 */
export function tintOfText(text: string, pool: readonly Tint[] = TINTS): Tint {
  return pool[[...text].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 997, 7) % pool.length]!
}
