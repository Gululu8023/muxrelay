import type { Plugin } from 'vue'

import { setSessionRecoveryHandler, setUnauthorizedHandler } from '@/api/request'
import { router } from '@/router'
import { pinia } from '@/stores'
import { useAuthStore } from '@/stores/modules/auth'

export const authPlugin: Plugin = {
  install(app) {
    const authStore = useAuthStore(pinia)

    async function redirectToLogin(loginMode = authStore.session?.role ?? 'admin') {
      const name = loginMode === 'key' ? 'key-portal' : 'login'
      authStore.invalidateSession()
      if (router.currentRoute.value.name !== name) await router.replace({ name })
    }

    setUnauthorizedHandler(() => redirectToLogin())
    setSessionRecoveryHandler(() => authStore.refreshSession())

    const channel = new BroadcastChannel('muxrelay-console-session')
    channel.onmessage = async () => {
      const entry = authStore.session?.role === 'key' || router.currentRoute.value.name === 'key-portal' ? '/key-usage' : '/login'
      // 其他标签页切换身份后先卸载旧数据，再向服务端读取新身份。
      authStore.invalidateSession()
      authStore.sessionChecked = false
      try {
        await authStore.checkAuth()
        await router.replace(authStore.isAdmin ? '/' : authStore.isAuthenticated ? '/key-usage' : entry)
      }
      catch {
        // 保留不可用状态，恢复联网时由下方导航重试处理。
      }
    }

    async function restoreInitialNavigation() {
      if (document.visibilityState !== 'visible' || authStore.loading || authStore.checking || authStore.sessionChecked)
        return
      try {
        // 首次导航被临时故障中止时，只重试路由守卫的只读校验
        await router.replace(`${window.location.pathname}${window.location.search}${window.location.hash}`)
      }
      catch {
        // 服务不可用不代表退出，恢复联网后仍可再次校验
      }
    }

    const resume = () => {
      void restoreInitialNavigation()
    }
    document.addEventListener('visibilitychange', resume)
    window.addEventListener('focus', resume)
    window.addEventListener('online', resume)
    app.onUnmount(() => {
      channel.close()
      document.removeEventListener('visibilitychange', resume)
      window.removeEventListener('focus', resume)
      window.removeEventListener('online', resume)
    })
  },
}
