import { readonly, ref } from 'vue'

export type ToastTone = 'info' | 'success' | 'warning' | 'danger'
export interface Toast { id: number, tone: ToastTone, text: string }

const toasts = ref<Toast[]>([])
let seq = 0

export function useToast() {
  function push(text: string, tone: ToastTone = 'info', ms = 3200) {
    const id = ++seq
    toasts.value.push({ id, tone, text })
    setTimeout(() => dismiss(id), ms)
  }
  function dismiss(id: number) {
    toasts.value = toasts.value.filter(t => t.id !== id)
  }
  return { toasts: readonly(toasts), push, dismiss }
}
