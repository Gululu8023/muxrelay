import { reactive, watch } from 'vue'

export type ThemeMode = 'light' | 'dark'
export type Density = 'compact' | 'standard' | 'relaxed'
export type RadiusScale = 'sm' | 'md' | 'lg'

export interface ThemeConfig {
  mode: ThemeMode
  accent: string
  density: Density
  radius: RadiusScale
}

const STORAGE_KEY = 'muxrelay-console-theme'
// 只有浅色、深色两种模式，不随系统切换；系统偏好仅用于首次访问（无本地记录）时的初始值。
const initialMode: ThemeMode = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
const DEFAULTS: ThemeConfig = { mode: initialMode, accent: '#2a9087', density: 'standard', radius: 'md' }

// 本地存储是外部输入；只接纳已验证的主题字段，避免附加字段进入持久状态。
function parseConfig(text: string): Partial<ThemeConfig> {
  const value: unknown = JSON.parse(text)
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid theme')
  const v = value as Record<string, unknown>, result: Partial<ThemeConfig> = {}
  // 旧版本可能存有 system：仍视为合法输入，但不再保留，回落到首次访问的初始值。
  if (v.mode === 'system') delete v.mode
  for (const [key, choices] of Object.entries({ mode: ['light', 'dark'], density: ['compact', 'standard', 'relaxed'], radius: ['sm', 'md', 'lg'] })) {
    if (!(key in v)) continue
    if (typeof v[key] !== 'string' || !choices.includes(v[key])) throw new Error('Invalid theme')
    Object.assign(result, { [key]: v[key] })
  }
  if ('accent' in v) {
    if (typeof v.accent !== 'string' || !/^#[0-9a-f]{6}$/i.test(v.accent)) throw new Error('Invalid theme')
    result.accent = v.accent
  }
  return result
}
function load(): ThemeConfig {
  // 界面仅提供明暗切换；固定密度、圆角和强调色，避免遗留自定义值改变设计。
  try { return { ...DEFAULTS, mode: parseConfig(localStorage.getItem(STORAGE_KEY) ?? '{}').mode ?? DEFAULTS.mode } }
  catch { return { ...DEFAULTS } }
}

/** 按 WCAG 相对亮度挑选强调色上的文字色，保证按钮文字可读。 */
function contrastOn(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex)
  if (!m)
    return '#ffffff'
  const n = Number.parseInt(m[1]!, 16)
  const lin = (c: number) => {
    const s = c / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  }
  const L = 0.2126 * lin((n >> 16) & 255) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255)
  // 白字对比度 = 1.05 / (L + 0.05)，黑字 = (L + 0.05) / 0.05，取较大者
  return 1.05 / (L + 0.05) >= (L + 0.05) / 0.05 ? '#ffffff' : '#0b0d12'
}

const config = reactive<ThemeConfig>(load())

function apply() {
  const root = document.documentElement
  root.dataset.theme = config.mode
  root.dataset.density = config.density
  root.dataset.radius = config.radius
  root.style.setProperty('--accent', config.accent)
  root.style.setProperty('--accent-contrast', contrastOn(config.accent))
}

let started = false

/** 主题单例：首次调用初始化 DOM 与持久化，后续调用共享明暗模式。 */
export function useTheme() {
  if (!started) {
    started = true
    watch(config, () => {
      apply()
      localStorage.setItem(STORAGE_KEY, JSON.stringify(config))
    }, { immediate: true, deep: true })
  }
  return { config }
}
