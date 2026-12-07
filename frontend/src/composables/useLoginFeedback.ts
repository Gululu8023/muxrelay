import { computed, onScopeDispose, ref } from 'vue'
import { ApiError } from '@/api/request'
import { t } from '@/i18n'
import { operationError } from '@/utils/errors'

export function useLoginFeedback(mode: 'admin' | 'key') {
  const error = ref<'credentials' | 'limited' | 'down' | 'other' | null>(null)
  const message = ref(''), remaining = ref<number | null>(null)
  let timer: ReturnType<typeof setInterval> | undefined
  function clear() { clearInterval(timer); error.value = null; remaining.value = null }
  onScopeDispose(() => clearInterval(timer))
  function failure(cause: unknown) {
    clear()
    if (cause instanceof ApiError && cause.kind === 'cancelled') return
    if (cause instanceof ApiError && cause.code === 40102) error.value = 'credentials'
    else if (cause instanceof ApiError && cause.status === 429) {
      error.value = 'limited'
      if (cause.retryAfterSeconds !== undefined) {
        const deadline = Date.now() + cause.retryAfterSeconds * 1000
        // 后台标签页的定时器可能被节流，按服务端等待截止时间计算，而非每次减一。
        const tick = () => { remaining.value = Math.max(0, Math.ceil((deadline - Date.now()) / 1000)); if (!remaining.value) clearInterval(timer) }
        tick(); timer = setInterval(tick, 1000)
      }
    } else if (cause instanceof ApiError && (cause.status >= 500 || cause.kind === 'network' || cause.kind === 'timeout')) error.value = 'down'
    else { error.value = 'other'; message.value = operationError(cause) }
  }
  const limited = computed(() => (remaining.value ?? 0) > 0)
  const waitLabel = computed(() => t('entry.wait', { seconds: remaining.value ?? 0 }))
  const title = computed(() => error.value === 'credentials' ? t(`entry.${mode}Invalid`) : t(`entry.${error.value ?? 'down'}Title`))
  const hint = computed(() => error.value === 'limited'
    ? remaining.value === null ? t('entry.waitUnknown') : limited.value ? waitLabel.value : t('entry.retryNow')
    : error.value === 'credentials' ? t(`entry.${mode}InvalidHint`) : error.value === 'other' ? message.value : t('entry.downHint'))
  return { error, limited, waitLabel, title, hint, clear, failure }
}
