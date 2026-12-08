<script setup lang="ts">
import { ArrowUpCircle, PanelLeft, PanelLeftClose } from '@lucide/vue'
import { computed, ref } from 'vue'
import { RouterLink, useRoute } from 'vue-router'
import { UIconButton } from '@/ui'
import { BRAND } from '@/brand/brand'
import BrandLogo from '@/brand/BrandLogo.vue'
import AccountMenu from './AccountMenu.vue'
import SystemUpdateDialog from './SystemUpdateDialog.vue'
import ThemeToggle from './ThemeToggle.vue'
import LocaleSwitch from './LocaleSwitch.vue'
import { NAV_GROUPS } from './nav'
import { getSystemVersion } from '@/api/modules/settings/system'
import { useRemoteData } from '@/composables/useRemoteData'
import { t } from '@/i18n'
import { useConnectionState } from '@/composables/useConnectionState'

defineProps<{ collapsed: boolean }>()
const emit = defineEmits<{ toggle: [] }>()
const route = useRoute()
const isActive = (name: string) => route.name === name
const updating = ref(false)
const { data: version, refresh: refreshVersion } = useRemoteData(signal => getSystemVersion({ signal, silent: true }))
// 连接提示消费现有 HTTP 观测，不代替系统各组件的健康诊断。
const { online } = useConnectionState()
const connectionText = computed(() => t(online.value === undefined ? 'console.system.connectionUnknown' : online.value ? 'console.system.connected' : 'console.system.disconnected'))
</script>
<template>
  <aside class="nav" :class="{ 'is-collapsed': collapsed }" :aria-label="t('console.nav.label')">
    <div class="nav__brand">
      <BrandLogo :size="collapsed ? 36 : 44" />
      <div v-if="!collapsed" class="nav__brand-text">
        <b>{{ BRAND.name }}</b>
        <button type="button" class="nav__ver mono" :class="{ 'has-update': version?.hasUpdate }" :title="t(version?.hasUpdate ? 'console.system.available' : 'console.system.check')" @click="updating = true">{{ version ? 'v' + version.version : '—' }}<ArrowUpCircle v-if="version?.hasUpdate" :size="11" /></button>
      </div>
    </div>
    <nav class="nav__groups">
      <div v-for="group in NAV_GROUPS" :key="group.label" class="nav__group">
        <div v-if="!collapsed" class="nav__group-label">{{ t(group.label) }}</div><hr v-else class="nav__rule">
        <RouterLink v-for="item in group.items" :key="item.name" :to="item.to" class="nav__item" :class="{ 'is-active': isActive(item.name) }" :title="collapsed ? t(item.label) : undefined" :aria-current="isActive(item.name) ? 'page' : undefined">
          <component :is="item.icon" :size="18" /><span v-if="!collapsed" class="nav__label">{{ t(item.label) }}</span>
        </RouterLink>
      </div>
    </nav>
    <div class="nav__foot">
      <!-- 胶囊只放短词（颜色已区分三种状态），完整说明放在 title 与 aria-label，避免长文案把右侧按钮挤出底栏 -->
      <div v-if="!collapsed" class="nav__status" :class="{ 'is-bad': online === false, 'is-unknown': online === undefined }" role="status" :title="connectionText" :aria-label="connectionText"><i class="nav__dot" /><span class="nav__st">{{ t('console.system.statusShort.' + (online === undefined ? 'unknown' : online ? 'online' : 'offline')) }}</span></div>
      <UIconButton v-else :label="t('console.system.check')" @click="updating = true"><ArrowUpCircle :size="16" /></UIconButton>
      <AccountMenu :collapsed="collapsed" /><LocaleSwitch /><ThemeToggle />
      <button type="button" class="nav__collapse" :aria-label="t(collapsed ? 'console.nav.expand' : 'console.nav.collapse')" @click="emit('toggle')"><PanelLeft v-if="collapsed" :size="16" /><PanelLeftClose v-else :size="16" /></button>
    </div>
    <SystemUpdateDialog :open="updating" @close="updating = false; refreshVersion()" />
  </aside>
</template>
<style scoped>
.nav {
  display: flex; flex-direction: column; width: var(--sidebar-w); flex: none; height: 100%;
  background: var(--surface); border-right: 1px solid var(--line); padding: var(--space-3) var(--space-4);
  transition: width var(--dur) var(--ease);
}
.nav.is-collapsed { width: var(--sidebar-w-collapsed); }
.nav__brand { display: flex; align-items: center; gap: 12px; padding: var(--space-2) 4px var(--space-5); min-height: 60px; }
.is-collapsed .nav__brand { justify-content: center; padding-inline: 0; }
.nav__brand-text { display: grid; justify-items: start; gap: 6px; min-width: 0; }
.nav__brand-text b { display: block; line-height: 1.1; font-size: var(--text-lg); font-weight: 800; }
/* 版本标签：有更新时转为成功色并带箭头，点击打开系统更新 */
.nav__ver { display: inline-flex; align-items: center; gap: 3px; height: 18px; padding: 0 6px; border: 0; border-radius: var(--radius-sm); background: var(--surface-2); color: var(--text-3); font-size: 10px; font-weight: 700; cursor: pointer; }
.nav__ver:hover { background: var(--surface-hover); color: var(--text-2); }
.nav__ver.has-update { background: var(--ok-soft); color: var(--ok); }
.nav__groups { flex: 1; overflow: auto; display: grid; align-content: start; }
/*
 * 比例参照旧版侧栏：菜单行距统一 50px（44 + 6），图标距侧栏边缘 30px。
 * 分组标题是分区标识而非菜单项：字号、字重都明显低一档，上留白大、下留白小，贴住所属分组。
 * 12 项 + 4 个分组标题约 720px，加品牌区与底栏可在 950px 基准视口内放下。
 */
.nav__group { display: grid; gap: 6px; }
.nav__group-label { padding: 18px 14px 4px; font-size: var(--text-xs); font-weight: 500; letter-spacing: 0.08em; color: var(--text-3); opacity: 0.85; }
.nav__group:first-child .nav__group-label { padding-top: 0; }
.nav__rule { width: 24px; margin: 10px auto; border: 0; border-top: 1px solid var(--line); }
.nav__group:first-child .nav__rule { display: none; }
.nav__item {
  position: relative; display: flex; align-items: center; gap: 12px; height: 44px; padding: 0 14px;
  border-radius: var(--radius-md); color: var(--text-2); font-size: 14px; font-weight: 600; text-decoration: none;
  transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
}
.is-collapsed .nav__item { justify-content: center; padding: 0; }
.nav__item:hover { background: var(--surface-hover); color: var(--text); text-decoration: none; }
.nav__item.is-active { background: var(--accent-soft); color: var(--accent-text); }
.nav__label { flex: 1; }
/* 底栏：状态与操作直接排在一条分隔线下，不再套浅底容器 */
/* 剩余宽度均分到各项之间：状态文案短时按钮均匀散开，文案长时间距自动收紧，不在胶囊后留一大段空白；gap 为最小间距 */
.nav__foot { display: flex; align-items: center; justify-content: space-between; gap: 4px; margin-top: var(--space-3); padding-top: var(--space-3); border-top: 1px solid var(--line); color: var(--text-2); font-size: var(--text-sm); }
.is-collapsed .nav__foot { flex-direction: column; }
.nav__st { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
/* 连通状态胶囊：在线绿、离线红、未知灰；允许收缩并省略，任何语言下都不挤出右侧按钮 */
.nav__status { display: inline-flex; align-items: center; gap: 6px; min-width: 0; height: 26px; padding: 0 10px; border-radius: 999px; white-space: nowrap; background: var(--ok-soft); color: var(--ok); font-weight: 600; }
.nav__status.is-bad { background: var(--danger-soft); color: var(--danger); }
.nav__status.is-unknown { background: var(--surface-hover); color: var(--text-3); }
.nav__dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
.nav__collapse { display: grid; place-items: center; width: 28px; height: 28px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text-3); cursor: pointer; }
.nav__collapse:hover { background: var(--surface-hover); color: var(--text); }
</style>
