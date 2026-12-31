<script setup lang="ts">
import { computed } from 'vue'
import type { Outcome } from '@/api/modules/quality'
import { formatDate, t } from '@/i18n'
import type { Tone } from '@/ui'

/** 最近几次成绩：历史为灰柱，本次为状态色，逐柱提示时间与成绩。纵轴固定从 0 到满分，不放大小波动。pending 表示本次没有可比成绩，只画历史。 */
const props = defineProps<{ outcome: Outcome, tone: Tone, at: string, pending: boolean }>()
const bars = computed(() => [...props.outcome.history.map(h => ({ value: h.correct, at: h.at, now: false })), ...(props.pending ? [] : [{ value: props.outcome.correct ?? 0, at: props.at, now: true }])])
const tip = computed(() => t('quality.scores', { list: bars.value.map(b => b.value).join(' / '), total: props.outcome.total }))
</script>

<template>
  <div class="sb" :class="'is-' + tone" role="img" :aria-label="tip">
    <span v-for="(bar, i) in bars" :key="i" :title="`${formatDate(bar.at)} · ${bar.value}/${outcome.total}${bar.now ? ' · ' + t('quality.thisRun') : ''}`"><i :class="{ 'is-now': bar.now }" :style="{ height: Math.max(6, bar.value / outcome.total * 100) + '%' }" /></span>
  </div>
</template>

<style scoped>
.sb { --now: var(--text-3); display: flex; height: 28px; }
.is-ok { --now: var(--c-ok-solid); } .is-warn { --now: var(--c-warn-solid); } .is-info { --now: var(--c-info-solid); }
.sb span { display: flex; align-items: flex-end; width: 14px; height: 100%; padding: 0 2px; } .sb i { width: 100%; border-radius: 2px 2px 0 0; background: var(--line-strong); } .sb i.is-now { background: var(--now); } .sb span:hover i { filter: brightness(.88); }
</style>
