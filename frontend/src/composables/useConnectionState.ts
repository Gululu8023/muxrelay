import { computed, onScopeDispose, ref } from 'vue'

// 只记录传输结果的时间，不保留响应、身份或凭据。
const lastResponse = ref(0), lastFailure = ref(0)
export function observeConnection(responded: boolean) { if (responded) lastResponse.value = Date.now(); else lastFailure.value = Date.now() }
export function useConnectionState() {
  const now = ref(Date.now())
  const timer = setInterval(() => { if (!document.hidden) now.value = Date.now() }, 10_000)
  onScopeDispose(() => clearInterval(timer))
  const online = computed(() => {
    const observedAt = Math.max(lastResponse.value, lastFailure.value)
    return !observedAt || now.value - observedAt >= 90_000 ? undefined : lastResponse.value >= lastFailure.value
  })
  return { online }
}
