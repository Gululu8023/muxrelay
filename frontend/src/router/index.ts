import { createRouter, createWebHistory } from 'vue-router'
import type { RouteRecordRaw } from 'vue-router'
import { useAuthStore } from '@/stores/modules/auth'
import { pinia } from '@/stores'

declare module 'vue-router' {
  interface RouteMeta {
    /** 受全局平台范围影响 */
    scoped?: boolean
    /** 受全局时间范围影响 */
    ranged?: boolean
    /** 不使用管理端外壳（登录页、Key 持有者端） */
    standalone?: boolean
  }
}

const routes: RouteRecordRaw[] = [
  { path: '/', name: 'dashboard', component: () => import('@/views/dashboard/index.vue'), meta: { scoped: true, ranged: true } },
  { path: '/requests', name: 'requests', component: () => import('@/views/requests/index.vue'), meta: { scoped: true, ranged: true } },
  { path: '/quality-checks', name: 'quality', component: () => import('@/views/quality/index.vue') },
  { path: '/accounts', name: 'accounts', component: () => import('@/views/accounts/index.vue'), meta: { scoped: true } },
  { path: '/proxies', name: 'proxies', component: () => import('@/views/proxies/index.vue') },
  { path: '/groups', name: 'groups', component: () => import('@/views/groups/index.vue') },
  { path: '/keys', name: 'keys', component: () => import('@/views/keys/index.vue') },
  { path: '/guard', name: 'guard', component: () => import('@/views/guard/index.vue'), meta: { scoped: true } },
  { path: '/privacy', name: 'privacy', component: () => import('@/views/privacy/index.vue') },
  { path: '/audit', name: 'audit', component: () => import('@/views/audit/index.vue'), meta: { ranged: true } },
  { path: '/pricing', name: 'pricing', component: () => import('@/views/pricing/index.vue'), meta: { scoped: true } },
  { path: '/backup', name: 'backup', component: () => import('@/views/backup/index.vue') },
  { path: '/settings', name: 'settings', component: () => import('@/views/settings/index.vue') },
  { path: '/login', name: 'login', component: () => import('@/views/login/index.vue'), meta: { standalone: true } },
  { path: '/key-usage', name: 'key-portal', component: () => import('@/views/key-portal/index.vue'), meta: { standalone: true } },
]

export const router = createRouter({ history: createWebHistory(), routes })

router.beforeEach(async (to) => {
  const auth = useAuthStore(pinia)
  // 状态检查失败必须中止导航，服务不可用不能被解释成身份已退出。
  if (!auth.sessionChecked)
    await auth.checkAuth()
  if (!auth.isAuthenticated)
    return to.name === 'login' || to.name === 'key-portal' ? true : { name: 'login' }
  const home = auth.isAdmin ? 'dashboard' : 'key-portal'
  if (to.name === 'login' || (to.name === 'key-portal') === auth.isAdmin)
    return { name: home }
  return true
})
