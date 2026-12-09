<script setup lang="ts">
import { ArrowRight, TriangleAlert } from '@lucide/vue'
import { RouterLink } from 'vue-router'
import type { RouteLocationRaw } from 'vue-router'
import { t } from '@/i18n'
import { USkeleton } from '@/ui'
import type { Tone } from '@/ui'

/**
 * 「需要处理」条：概览页最先回答"现在有没有问题"。
 * 只在有事项时出现（没有事项整条不显示）；每一项是带筛选参数的链接，点击直达对应列表。
 */
export interface AttentionItem { key: string, label: string, count: number, tone: Tone, to: RouteLocationRaw }

/** title 缺省为「需要处理」；其他页面的同类提示条可传入自己的标题。 */
defineProps<{ items: AttentionItem[], loading?: boolean, title?: string }>()
</script>

<template>
  <div v-if="loading || items.length" class="ab" role="status">
    <USkeleton v-if="loading" width="260px" height="18px" />
    <template v-else-if="items.length">
      <TriangleAlert :size="16" class="ab__icon" />
      <b>{{ title ?? t('console.dashboard.attention') }}</b>
      <RouterLink v-for="it in items" :key="it.key" :to="it.to" class="ab__item" :class="`is-${it.tone}`">
        <span class="num">{{ it.count }}</span> {{ it.label }}
        <ArrowRight :size="13" />
      </RouterLink>
    </template>
  </div>
</template>

<style scoped>
.ab {
  display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; min-height: 44px; padding: 0 var(--space-4);
  /* 与账号状态卡片同一色块浓度：页面级“需要处理”和状态汇总同属一类，不用正文提示的浅底 */
  background: color-mix(in srgb, var(--warn-solid) var(--stat-mix), var(--surface)); border: 1px solid color-mix(in srgb, var(--warn-solid) var(--cmix-border), var(--surface)); border-radius: var(--radius-lg);
}
.ab.is-ok { background: color-mix(in srgb, var(--ok-solid) var(--stat-mix), var(--surface)); border-color: color-mix(in srgb, var(--ok-solid) var(--cmix-border), var(--surface)); }
.ab__icon { color: var(--warn); }
.is-ok .ab__icon { color: var(--ok); }
.ab__item {
  display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; border-radius: var(--radius-pill);
  background: var(--surface); color: var(--text); font-weight: 550; font-size: var(--text-sm); text-decoration: none;
  border: 1px solid var(--line);
}
.ab__item:hover { border-color: var(--text-3); text-decoration: none; }
.ab__item .num { font-weight: 700; }
.ab__item.is-danger .num { color: var(--danger); }
.ab__item.is-warn .num { color: var(--warn); }
.ab__item.is-info .num { color: var(--info); }
</style>
