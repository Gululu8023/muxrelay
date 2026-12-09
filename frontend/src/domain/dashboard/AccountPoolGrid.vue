<script setup lang="ts">
import { computed } from 'vue'
import { t } from '@/i18n'
import type { DashboardPoolAccount } from '@/api/modules/dashboard'
const tone = (status: DashboardPoolAccount['status']) => ({ normal: 'ok', quota_paused: 'warn', quota_exhausted: 'warn', rate_limited: 'info', disabled: 'neutral', error: 'danger' })[status]

/**
 * 账号池格子图：一格一个账号，颜色即状态，悬停显示名称。只读，不跳转。
 * 不滚动：账号超过 max 个时，所有非正常账号仍逐个显示（运维只关心有问题的），
 * 其余正常账号折叠成最后一个「+N」格，悬停说明数量。
 */
const props = withDefaults(defineProps<{ accounts: DashboardPoolAccount[], max?: number }>(), { max: 96 })
const view = computed(() => {
  if (props.accounts.length <= props.max)
    return { cells: props.accounts, folded: 0 }
  const bad = props.accounts.filter(a => a.status !== 'normal')
  const okShown = Math.max(0, props.max - bad.length - 1)
  const ok = props.accounts.filter(a => a.status === 'normal')
  return { cells: [...bad, ...ok.slice(0, okShown)], folded: ok.length - okShown }
})
</script>

<template>
  <div class="pg" role="list">
    <div
      v-for="a in view.cells" :key="a.id" role="listitem" class="pg__cell" :class="`is-${tone(a.status)}`"
      :title="`${a.name || t('accountDisplay.unnamed')} · ${t('console.dashboard.poolStates.' + ({ normal:'normal',quota_paused:'quotaPaused',quota_exhausted:'quotaExhausted',rate_limited:'rateLimited',disabled:'disabled',error:'error' }[a.status]))}`" :aria-label="`${a.name || t('accountDisplay.unnamed')}，${t('console.dashboard.poolStates.' + ({ normal:'normal',quota_paused:'quotaPaused',quota_exhausted:'quotaExhausted',rate_limited:'rateLimited',disabled:'disabled',error:'error' }[a.status]))}`"
    />
    <div v-if="view.folded" role="listitem" class="pg__more" :title="t('console.dashboard.v53ede706bf', { value0: view.folded })">+{{ view.folded }}</div>
  </div>
</template>

<style scoped>
/* 固定 18px 方格：按 1fr 拉伸时 48 个账号会变成 28px 的大块、排满三行；固定尺寸一行能放下更多，留白也更少 */
.pg { display: grid; grid-template-columns: repeat(auto-fill, 18px); gap: 4px; align-content: start; }
.pg__cell { aspect-ratio: 1; border-radius: calc(var(--radius-sm) + 1px); }
/* 悬停：上浮并放大，带投影；格子图不滚动，放大不会产生滚动条 */
.pg__cell { transition: transform var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease); }
.pg__cell:hover { position: relative; z-index: 1; transform: translateY(-2px) scale(1.3); box-shadow: var(--shadow-2); }
.pg__cell.is-ok { background: var(--ok-solid); }
.pg__cell.is-warn { background: var(--warn-solid); }
.pg__cell.is-info { background: var(--info-solid); }
.pg__cell.is-danger { background: var(--danger-solid); }
.pg__cell.is-neutral { background: var(--line-strong); }
.pg__more { grid-column: span 2; display: grid; place-items: center; height: 100%; min-height: 18px; border-radius: calc(var(--radius-sm) + 1px); background: var(--ok-soft); color: var(--ok); font-size: var(--text-xs); font-weight: 650; }
</style>
