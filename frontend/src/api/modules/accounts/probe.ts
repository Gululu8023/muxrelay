import { ApiError, requestStream } from '../../request'
import { t } from '@/i18n'
export type ProbeEvent =
  | { type: 'test_start', model: string, occurredAt: string }
  | { type: 'content', text: string, occurredAt: string }
  | { type: 'stages', stages: { stage: string, elapsedMs: number, durationMs: number, succeeded: boolean }[], occurredAt: string }
  | { type: 'test_complete', success: boolean, occurredAt: string }
  | { type: 'error', source: string, gatewayErrorCode: string, proxyHint: string | null, sendState: string | null, upstreamStatus: number | null, occurredAt: string }
export async function probeAccount(accountId: string, modelId: string, onEvent: (event: ProbeEvent) => void, signal: AbortSignal) {
  const response = await requestStream({ url: '/api/admin/accounts/connection-test', method: 'GET', params: { accountId, modelId }, timeout: 0, signal, silent: true }, {
    maximumBytes: 64 * 1024, accept: response => response.status === 200 && !!response.header('content-type')?.includes('text/event-stream'),
  })
  const reader = response.body?.getReader()
  if (!reader) throw new ApiError(t('console.account.probe.incomplete'), 502)
  const decoder = new TextDecoder()
  let buffer = '', terminal = false, bytes = 0
  try {
    while (!signal.aborted && !terminal) {
      const { value, done } = await reader.read()
      if (done) break
      bytes += value.byteLength
      if (bytes > 1024 * 1024) throw new ApiError(t('console.account.probe.tooLarge'), 502)
      buffer += decoder.decode(value, { stream: true })
      buffer = buffer.replace(/\r\n/g, '\n')
      let end: number
      while ((end = buffer.indexOf('\n\n')) !== -1) {
        const frame = buffer.slice(0, end); buffer = buffer.slice(end + 2)
        const raw = frame.split('\n').filter(line => line.startsWith('data:')).map(line => line.slice(5).trimStart()).join('\n')
        if (!raw) continue
        let event: ProbeEvent
        try { event = JSON.parse(raw) as ProbeEvent }
        catch { throw new ApiError(t('console.account.probe.invalid'), 502) }
        if (!event || typeof event !== 'object' || typeof event.type !== 'string') throw new ApiError(t('console.account.probe.invalid'), 502)
        if (['test_start', 'content', 'stages', 'test_complete', 'error'].includes(event.type)) onEvent(event)
        terminal = event.type === 'test_complete' || event.type === 'error'
        if (terminal) break
      }
    }
    if (!terminal && !signal.aborted) throw new ApiError(t('console.account.probe.incomplete'), 502)
  } finally {
    // 不使用 EventSource 自动重连：连接测试会实际发送上游请求，断流不能自动重放。
    try { await reader.cancel() } finally { reader.releaseLock() }
  }
}
