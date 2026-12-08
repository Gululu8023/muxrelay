<script setup lang="ts">
import { nextTick, onScopeDispose, ref, watch } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import SidebarNav from './SidebarNav.vue'
import TaskTray from './TaskTray.vue'
import { provideProxyTasks } from '@/domain/proxy/useProxyTasks'
import { useTimeRange } from '@/composables/useTimeRange'
import { provideTaskState } from '@/composables/useTaskState'
import { providePageCache } from '@/composables/usePageCache'

/**
 * 管理端外壳：侧栏 + 内容区，另挂载全局的任务托盘。没有顶栏，
 * 每个页面自带头部（标题、平台范围、说明）。登录页与 Key 持有者端不使用此外壳。
 * 全站共用一个内容容器：撑满内容区、不设宽度上限，所有页面一致，
 * 不存在「有的页面居中、有的撑满」的切换。滚动条槽位固定，避免出现滚动条时内容横向抖动。
 * 列表型页面（.page-fill）由列表面板内部滚动，混合型页面（.page-flow）由内容区滚动。
 */
const collapsed = ref(localStorage.getItem('muxrelay-console-nav-collapsed') === '1')
provideProxyTasks()
provideTaskState()
providePageCache()
const content = ref<HTMLElement | null>(null)
const positions = new Map<string, { top: number, tables: { top: number, left: number }[] }>()
const route = useRoute(), { refreshTime } = useTimeRange()
const router = useRouter()
const removeBefore = router.beforeEach((to, from) => {
  if (to.path !== from.path) positions.set(from.path, { top: content.value?.scrollTop ?? 0, tables: [...content.value?.querySelectorAll<HTMLElement>('.u-table') ?? []].map(table => ({ top: table.scrollTop, left: table.scrollLeft })) })
})
const removeAfter = router.afterEach((to, from, failure) => {
  if (!failure && to.path !== from.path) void nextTick(() => {
    const position = positions.get(to.path)
    content.value?.scrollTo({ top: position?.top ?? 0 })
    content.value?.querySelectorAll<HTMLElement>('.u-table').forEach((table, index) => table.scrollTo({ top: position?.tables[index]?.top ?? 0, left: position?.tables[index]?.left ?? 0 }))
  })
})
onScopeDispose(() => { removeBefore(); removeAfter() })
// 进入页面时推进共享锚点；页内翻页、排序和查询参数变化保持同一窗口。
watch(() => route.path, refreshTime, { immediate: true, flush: 'sync' })
watch(collapsed, v => localStorage.setItem('muxrelay-console-nav-collapsed', v ? '1' : '0'))
</script>

<template>
  <div class="shell">
    <SidebarNav :collapsed="collapsed" @toggle="collapsed = !collapsed" />
    <main ref="content" class="shell__content">
      <div class="shell__inner"><RouterView v-slot="{ Component }"><KeepAlive include="RequestsView"><component :is="Component" /></KeepAlive></RouterView></div>
    </main>
    <TaskTray />
  </div>
</template>

<style scoped>
.shell { display: flex; height: 100%; }
.shell__content { flex: 1; min-width: 0; min-height: 0; overflow: auto; }
.shell__inner { width: 100%; min-height: 100%; height: 100%; }
@media (max-width: 960px) { .shell :deep(.nav:not(.is-collapsed)) { width: var(--sidebar-w-collapsed); } }
</style>
