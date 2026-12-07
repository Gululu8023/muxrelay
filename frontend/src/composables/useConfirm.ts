import { readonly, shallowRef } from 'vue'

export interface ConfirmRequest {
  message: string
  title?: string
  confirmText?: string
  /** 破坏性或不可撤销的操作：确认按钮用危险色 */
  danger?: boolean
}
interface Pending extends ConfirmRequest { resolve: (ok: boolean) => void }

const pending = shallowRef<Pending | null>(null)

/**
 * 全站唯一的确认弹窗（由 UConfirmHost 渲染），替代浏览器原生 confirm。
 * confirm() 返回 Promise：确认为 true，取消、Esc、点遮罩为 false；可直接用于异步路由守卫。
 * 同一时刻只有一个确认，新请求会让尚未作答的旧请求按取消结束，调用方不会悬挂。
 */
export function useConfirm() {
  function confirm(request: ConfirmRequest | string): Promise<boolean> {
    pending.value?.resolve(false)
    return new Promise((resolve) => {
      pending.value = { ...(typeof request === 'string' ? { message: request } : request), resolve }
    })
  }
  function settle(ok: boolean) {
    const current = pending.value
    if (!current) return
    pending.value = null
    current.resolve(ok)
  }
  return { pending: readonly(pending), confirm, settle }
}
