/**
 * 指标图标色：同一个指标在全站固定同一色相，颜色才有含义（看到紫色就知道是延迟）。
 * 只用于指标类图标块；状态类（正常、异常、受限）仍用语义色 tone。
 */
export const METRIC_HUE = {
  accounts: 'green',
  requests: 'blue',
  tokens: 'cyan',
  cost: 'orange',
  success: 'green',
  latency: 'purple',
  cache: 'purple',
  errors: 'red',
} as const

export type MetricHue = typeof METRIC_HUE[keyof typeof METRIC_HUE]
