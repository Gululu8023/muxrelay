import type { TokenObservations } from '@/api/modules/usage'
import type { ChartSeries } from '@/ui'
import { t } from '@/i18n'

interface TokenPoint {
  requests: number
  inputTokens: number | null
  outputTokens: number | null
  cachedInputTokens: number | null
  cacheWriteInputTokens: number | null
  reasoningOutputTokens: number | null
  tokenObservations: TokenObservations
}

/** 各字段的已知合计可能来自不同请求，只有全桶都有对应观测时才能相减并堆叠。 */
export function tokenTrendSeries(points: TokenPoint[]): ChartSeries[] {
  const inputSplit = points.map(point => point.requests > 0
    && [point.tokenObservations.input, point.tokenObservations.cachedInput, point.tokenObservations.cacheWriteInput].every(count => count === point.requests)
    && point.inputTokens != null && point.cachedInputTokens != null && point.cacheWriteInputTokens != null
    && point.inputTokens >= point.cachedInputTokens + point.cacheWriteInputTokens)
  const outputSplit = points.map(point => point.requests > 0
    && [point.tokenObservations.output, point.tokenObservations.reasoningOutput].every(count => count === point.requests)
    && point.outputTokens != null && point.reasoningOutputTokens != null
    && point.outputTokens >= point.reasoningOutputTokens)
  const series: ChartSeries[] = [
    { name: t('console.dashboard.v0fe4534d3c'), color: 'var(--info-solid)', values: points.map((point, i) => inputSplit[i] ? point.inputTokens! - point.cachedInputTokens! - point.cacheWriteInputTokens! : null), type: 'bar', stack: 'in' },
    { name: t('console.requests.tokens.cachedInputTokens'), color: 'var(--c-purple-solid)', values: points.map((point, i) => inputSplit[i] ? point.cachedInputTokens : null), type: 'bar', stack: 'in' },
    { name: t('console.requests.tokens.cacheWriteInputTokens'), color: 'var(--text-3)', values: points.map((point, i) => inputSplit[i] ? point.cacheWriteInputTokens : null), type: 'bar', stack: 'in' },
    { name: t('console.requests.tokens.inputTokens'), color: 'var(--info-solid)', values: points.map((point, i) => !inputSplit[i] && point.tokenObservations.input ? point.inputTokens : null), fill: false },
    { name: t('console.requests.nonReasoningOutput'), color: 'var(--ok-solid)', values: points.map((point, i) => outputSplit[i] ? point.outputTokens! - point.reasoningOutputTokens! : null), type: 'bar', stack: 'out' },
    { name: t('console.requests.tokens.reasoningOutputTokens'), color: 'var(--warn-solid)', values: points.map((point, i) => outputSplit[i] ? point.reasoningOutputTokens : null), type: 'bar', stack: 'out' },
    { name: t('console.requests.tokens.outputTokens'), color: 'var(--ok-solid)', values: points.map((point, i) => !outputSplit[i] && point.tokenObservations.output ? point.outputTokens : null), fill: false },
    // 不完整桶仍展示各自已知的子项合计，只禁用跨样本相减与堆叠。
    { name: t('console.requests.observedTokenSeries', { label: t('console.requests.tokens.cachedInputTokens') }), color: 'var(--c-purple-solid)', values: points.map((point, i) => !inputSplit[i] && point.tokenObservations.cachedInput ? point.cachedInputTokens : null), fill: false },
    { name: t('console.requests.observedTokenSeries', { label: t('console.requests.tokens.cacheWriteInputTokens') }), color: 'var(--text-3)', values: points.map((point, i) => !inputSplit[i] && point.tokenObservations.cacheWriteInput ? point.cacheWriteInputTokens : null), fill: false },
    { name: t('console.requests.observedTokenSeries', { label: t('console.requests.tokens.reasoningOutputTokens') }), color: 'var(--warn-solid)', values: points.map((point, i) => !outputSplit[i] && point.tokenObservations.reasoningOutput ? point.reasoningOutputTokens : null), fill: false },
  ]
  return series.filter(item => item.values.some(value => value != null))
}
