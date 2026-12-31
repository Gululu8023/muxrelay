<script setup lang="ts">
import { computed, ref } from 'vue'
import { ChevronDown, ChevronUp, Copy, Info, LoaderCircle } from '@lucide/vue'
import { t } from '@/i18n'
import { UBadge, UIconButton } from '@/ui'
import { countNumbers, identity, isActive, rowsOf, statusOf, type Sheet } from './present'
import { useClamp } from './useClamp'
import { useCopy } from './useCopy'

/** 上方是识别结论，下方三份样本并排。三份样本合在一起才得出一个结论，没有单题对错。 */
const props = defineProps<{ sheet: Sheet }>()
const { copyRequest } = useCopy()
const run = computed(() => props.sheet.run), who = computed(() => identity(run.value)), rows = computed(() => rowsOf(props.sheet))
// 最多列出四个候选。结论不符时保留所选模型一行，便于对照。
const ranking = computed(() => {
  const list = (run.value?.fingerprint?.results ?? []).map(r => ({ name: r.model, value: (r.probability ?? 0) * 100 })), top = list.slice(0, 4)
  const target = list.find(r => r.name === who.value.target)
  return who.value.state === 'mismatch' && target && !top.includes(target) ? [...top.slice(0, 3), target] : top
})
const badge = computed(() => who.value.state === 'match' ? 'ok' : who.value.state === 'mismatch' ? 'warn' : 'neutral')
const none = computed(() => {
  if (who.value.state === 'unlisted') return t('quality.unlistedModel', { model: who.value.target })
  const r = run.value
  if (!r) return t('quality.beforeSamples')
  if (isActive(r)) return t('quality.collecting')
  if (r.status !== 'completed') return statusOf(r)
  return t(r.fingerprint && r.outcome && r.outcome.valid < r.outcome.total ? 'quality.noSample' : 'quality.unidentified')
})

// 各题独立展开，只压缩本列的回答区，换题后恢复收起
const asks = ref<HTMLElement[]>([])
const { opened, long, toggle } = useClamp(asks, () => rows.value.map(x => x.question.prompt).join('\0'))
</script>

<template>
  <div class="rf">
    <section class="rf__top" :class="'w-' + who.state">
      <div>
        <h3>{{ t('quality.identity') }}<span tabindex="0" :title="t('quality.guess')" :aria-label="t('quality.guess')"><Info :size="13" /></span></h3>
        <strong>{{ who.actual ?? '—' }}</strong>
        <p><UBadge :tone="badge">{{ statusOf(run) }}</UBadge><template v-if="run">{{ t('quality.chosenModel', { model: run.model }) }}</template></p>
      </div>
      <div>
        <h3>{{ t('quality.ranking') }}</h3>
        <template v-if="who.actual"><div v-for="(r, i) in ranking" :key="r.name" class="rf__bar" :class="{ 'is-top': i === 0 }"><b :title="r.name">{{ r.name }}<UBadge v-if="who.state === 'mismatch' && r.name === who.target">{{ t('quality.chosenShort') }}</UBadge></b><i><u :style="{ width: r.value + '%' }" /></i><span>{{ r.value.toFixed(1) }}%</span></div></template>
        <p v-else class="rf__none">{{ none }}</p>
      </div>
    </section>
    <div class="rf__samples">
      <article v-for="x in rows" :key="x.index">
        <header><h3>{{ t('quality.sample', { n: x.index + 1 }) }}</h3><UBadge :tone="x.tone"><LoaderCircle v-if="x.cell === 'run'" :size="11" class="is-spin" />{{ x.label }}</UBadge><small>{{ x.time }}</small><UIconButton v-if="x.item" size="sm" :label="t(x.item.request ? 'quality.copyRequest' : 'quality.noRequest')" :disabled="!x.item.request" @click="copyRequest(x)"><Copy :size="14" /></UIconButton></header>
        <h4>{{ t('quality.question') }}<button v-if="long.includes(x.index)" type="button" :aria-expanded="opened.includes(x.index)" @click="toggle(x.index)">{{ t(opened.includes(x.index) ? 'quality.collapse' : 'quality.expand') }}<component :is="opened.includes(x.index) ? ChevronUp : ChevronDown" :size="13" /></button></h4>
        <pre ref="asks" class="rf__ask" :class="{ 'is-open': opened.includes(x.index) }" :data-index="x.index">{{ x.question.prompt }}</pre>
        <h4>{{ t('quality.reply') }}<em v-if="x.note">{{ x.note }}</em></h4>
        <pre class="rf__reply" :class="{ 'is-empty': !x.item?.answer }">{{ x.reply || x.label }}</pre>
        <small v-if="x.question.count" class="rf__count">{{ t('quality.numbers', { n: x.item?.diagnostic?.parsed_numbers ?? countNumbers(x.item?.answer ?? ''), total: x.question.count }) }}</small>
      </article>
    </div>
  </div>
</template>

<style scoped>
.rf { container-type: inline-size; display: flex; flex-direction: column; }
.rf__top { flex: none; display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 3fr); gap: var(--space-5) 40px; min-height: 186px; padding: var(--space-5); } h3 { display: flex; align-items: center; gap: 5px; font-size: var(--text-md); font-weight: 650; } h3 span { display: inline-flex; color: var(--text-3); cursor: pointer; } h3 span:hover { color: var(--text-2); }
strong { display: block; margin: 14px 0 10px; font-size: 30px; font-weight: 700; line-height: 40px; overflow-wrap: anywhere; } .w-mismatch strong { color: var(--warn); } .rf__top p { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 10px; color: var(--text-2); } .rf__top .rf__none { margin-top: 24px; color: var(--text-3); }
.rf__bar { display: grid; grid-template-columns: minmax(0, 200px) minmax(60px, 1fr) 52px; align-items: center; gap: 12px; height: 30px; } h3 + .rf__bar { margin-top: 6px; } .rf__bar b { display: flex; align-items: center; gap: 6px; overflow: hidden; white-space: nowrap; color: var(--text-2); font-weight: 500; } .rf__bar.is-top b { color: var(--text); font-weight: 650; } .rf__bar i { height: 10px; border-radius: 4px; background: var(--progress-track); overflow: hidden; } .rf__bar u { display: block; height: 100%; border-radius: 0 4px 4px 0; background: var(--text-3); } .is-top u { background: var(--c-ok-solid); } .w-mismatch .is-top u { background: var(--c-warn-solid); } .rf__bar span { text-align: right; font-variant-numeric: tabular-nums; }
/* 收起时题目固定占四行，三列回答对齐。展开后只压缩本列回答，低于最小高度时由结果区整体滚动 */
.rf__samples { flex: 1 0 auto; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); border-top: 1px solid var(--line); } article { display: flex; flex-direction: column; min-width: 0; padding: var(--space-4) var(--space-5) var(--space-5); } article + article { border-left: 1px solid var(--line); }
header { flex: none; display: flex; align-items: center; gap: 8px; min-height: 28px; } header small { margin-left: auto; color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; } h4 { flex: none; display: flex; align-items: center; margin: 10px 0 4px; color: var(--text-3); font-size: var(--text-sm); font-weight: 500; }
pre { margin: 0; font: inherit; line-height: 1.7; white-space: pre-wrap; overflow-wrap: anywhere; } .rf__ask { flex: none; min-height: 6.8em; } .rf__ask:not(.is-open) { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 4; line-clamp: 4; overflow: hidden; } .rf__reply { flex: 1 0 200px; min-height: 0; padding: 10px 12px; border-radius: var(--radius-md); overflow: auto; background: var(--surface-2); color: var(--text-2); font-variant-numeric: tabular-nums; } .rf__reply.is-empty { display: grid; place-content: center; color: var(--text-3); }
.rf__count { flex: none; margin-top: 8px; color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
h4 button { display: inline-flex; align-items: center; gap: 3px; margin-left: auto; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; cursor: pointer; } h4 button:hover { text-decoration: underline; }
h4 em { margin-left: 8px; color: var(--warn); font-style: normal; }
.is-spin { animation: spin 1.1s linear infinite; } @keyframes spin { to { transform: rotate(1turn); } } @media (prefers-reduced-motion: reduce) { .is-spin { animation: none; } }
@container (max-width: 680px) { .rf__top { grid-template-columns: minmax(0, 1fr); } .rf__samples { flex: none; grid-template-columns: minmax(0, 1fr); } .rf__ask { min-height: 0; } article + article { border-left: 0; border-top: 1px solid var(--line); } .rf__reply { flex: none; max-height: 220px; } }
</style>
