import { ChartColumn, DatabaseBackup, EyeOff, Fingerprint, Globe, KeyRound, Layers, LayoutDashboard, ScrollText, Settings, ShieldCheck, Tags, Users } from '@lucide/vue'

/**
 * 导航按任务分组。菜单用用户熟悉的业务说法（如「账号管理」），长度尽量一致便于扫读，但不为凑字数牺牲含义；
 * 区分上游账号、客户端密钥等精确含义放在各页标题下的说明里，不加在菜单上。
 * 路由 name 与 router 保持一致。
 */
export interface NavItem {
  name: string
  label: string
  to: string
  icon: object
}
export interface NavGroup { label: string, items: NavItem[] }

export const NAV_GROUPS: NavGroup[] = [
  {
    label: 'console.nav.monitor',
    items: [
      { name: 'dashboard', label: 'console.nav.dashboard', to: '/', icon: LayoutDashboard },
      { name: 'requests', label: 'console.nav.requests', to: '/requests', icon: ChartColumn },
      { name: 'quality', label: 'quality.title', to: '/quality-checks', icon: Fingerprint },
    ],
  },
  {
    label: 'console.nav.resources',
    items: [
      { name: 'accounts', label: 'console.nav.accounts', to: '/accounts', icon: Users },
      { name: 'proxies', label: 'console.nav.proxies', to: '/proxies', icon: Globe },
      { name: 'groups', label: 'console.nav.groups', to: '/groups', icon: Layers },
      { name: 'keys', label: 'console.nav.keys', to: '/keys', icon: KeyRound },
    ],
  },
  {
    label: 'console.nav.security',
    items: [
      { name: 'guard', label: 'console.nav.guard', to: '/guard', icon: ShieldCheck },
      { name: 'privacy', label: 'console.nav.privacy', to: '/privacy', icon: EyeOff },
      { name: 'audit', label: 'console.nav.audit', to: '/audit', icon: ScrollText },
    ],
  },
  {
    label: 'console.nav.system',
    items: [
      { name: 'settings', label: 'console.nav.settings', to: '/settings', icon: Settings },
      { name: 'pricing', label: 'console.nav.pricing', to: '/pricing', icon: Tags },
      { name: 'backup', label: 'console.nav.backup', to: '/backup', icon: DatabaseBackup },
    ],
  },
]

export const ALL_NAV = NAV_GROUPS.flatMap(g => g.items)
