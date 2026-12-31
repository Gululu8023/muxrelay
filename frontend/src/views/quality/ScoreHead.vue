<script setup lang="ts">
import { computed } from 'vue'
import { t } from '@/i18n'
import { UBadge } from '@/ui'
import { hasScore, scoreOf, statusOf, summaryOf, type Row, type Sheet } from './present'
import ScoreBars from './ScoreBars.vue'

/** 推理测试和糖果测试共用的成绩栏 */
const props = defineProps<{ sheet: Sheet, rows: Row[] }>()
const score = computed(() => scoreOf(props.sheet, props.rows))
const outcome = computed(() => props.sheet.run?.outcome), tone = computed(() => props.sheet.run ? summaryOf(props.sheet.run).tone : 'neutral')
const comparable = computed(() => props.sheet.run?.status === 'completed' && hasScore(outcome.value))
</script>

<template>
  <header>
    <div><strong>{{ score.value }}<small>{{ score.suffix }}</small></strong><UBadge :tone="tone">{{ statusOf(sheet.run) }}</UBadge></div>
    <dl><dt :title="t('quality.baseHint')">{{ t('quality.base') }}</dt><dd>{{ outcome?.baseline ?? '—' }}</dd></dl>
    <dl><dt>{{ t('quality.recent') }}</dt><dd><ScoreBars v-if="outcome && (comparable || outcome.history.length)" :outcome="outcome" :tone="tone" :at="sheet.run!.createdAt" :pending="!comparable" /><template v-else>—</template></dd></dl>
  </header>
</template>

<style scoped>
header { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 12px 40px; } header > div:first-child { display: flex; align-items: center; gap: 12px; }
strong { font-size: 36px; font-weight: 700; line-height: 44px; font-variant-numeric: tabular-nums; } strong small { color: var(--text-3); font-size: var(--text-xl); font-weight: 550; }
dl, dd { margin: 0; } dt { color: var(--text-3); font-size: var(--text-sm); font-weight: 500; } dd { display: flex; align-items: flex-end; height: 30px; font-size: var(--text-lg); font-weight: 650; }
</style>
