<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { Check, ChevronDown, ChevronUp, CircleAlert, CircleHelp, Clock, Copy, LoaderCircle, Minus, X } from '@lucide/vue'
import { t } from '@/i18n'
import { UBadge, UIconButton, USegmented } from '@/ui'
import { questionTitle, rowsOf, type Cell, type Sheet } from './present'
import { blocksOf, kindIcon } from './reasoning'
import ScoreHead from './ScoreHead.vue'
import { useClamp } from './useClamp'
import { useCopy } from './useCopy'

/** 右侧连续排列全部题目，左侧是目录和对错。检测中不自动滚动，避免打断阅读。 */
const props = defineProps<{ sheet: Sheet }>()
const { copyRequest } = useCopy()
const ICONS: Record<Exclude<Cell, 'wait'>, object> = { ok: Check, wrong: X, void: CircleHelp, error: CircleAlert, run: LoaderCircle, hold: Clock, stop: Minus }
const GAP = 12
const rows = computed(() => rowsOf(props.sheet)), wrong = computed(() => rows.value.filter(x => x.cell === 'wrong'))
const invalid = computed(() => rows.value.filter(x => x.cell === 'void' || x.cell === 'error'))
const filters = computed(() => [
  { value: 'all' as const, label: t('quality.allOf', { n: rows.value.length }) },
  ...wrong.value.length ? [{ value: 'wrong' as const, label: t('quality.wrongOf', { n: wrong.value.length }) }] : [],
  ...invalid.value.length ? [{ value: 'invalid' as const, label: t('quality.invalidOf', { n: invalid.value.length }) }] : [],
])
const view = ref<'all' | 'wrong' | 'invalid'>('all'), chosen = ref<number>()
const listEl = ref<HTMLElement>(), flowEl = ref<HTMLElement>(), asks = ref<HTMLElement[]>([]), replies = ref<HTMLElement[]>([])
const list = computed(() => view.value === 'wrong' ? wrong.value : view.value === 'invalid' ? invalid.value : rows.value)
const current = computed(() => (list.value.find(x => x.index === chosen.value) ?? list.value[0])?.index)
const key = () => [props.sheet.run?.id, ...props.sheet.questions.map(q => q.prompt)].join('\0')
// 题目和回答各自限高，由一个按钮一起展开
const { opened, long: longAsk, toggle } = useClamp(asks, key, () => list.value.map(x => x.index).join())
const { long: longReply } = useClamp(replies, key, () => list.value.map(x => x.index + x.cell + x.reply).join('\0'), opened)

const selected = () => listEl.value?.querySelector<HTMLElement>('[aria-current=true]')
watch(current, () => nextTick(() => selected()?.scrollIntoView({ block: 'nearest' })))
// 换了一套题或切换筛选后从头显示
watch(key, () => { view.value = 'all'; chosen.value = undefined })
watch(view, () => { opened.value = [] })
watch(filters, options => { if (!options.some(o => o.value === view.value)) view.value = 'all' })
watch([key, view], () => { chosen.value = undefined; flowEl.value?.scrollTo({ top: 0 }) }, { flush: 'post' })

const articles = () => [...flowEl.value?.querySelectorAll<HTMLElement>('article') ?? []]
/** 末尾的题滚不到顶部，点选触发的滚动不能再按位置改写高亮。 */
let jumping = false
function jump(index: number) {
  const flow = flowEl.value, el = articles().find(x => Number(x.dataset.index) === index)
  chosen.value = index
  if (!flow || !el) return
  // 窄屏时题目随外层滚动
  if (flow.scrollHeight <= flow.clientHeight + 1) { if (getComputedStyle(flow).overflowY === 'visible') el.scrollIntoView({ block: 'start' }); return }
  const before = flow.scrollTop
  flow.scrollTo({ top: el.offsetTop - GAP })
  jumping = flow.scrollTop !== before
}
function follow() {
  if (jumping) { jumping = false; return }
  const flow = flowEl.value!, all = articles()
  const end = flow.scrollTop + flow.clientHeight >= flow.scrollHeight - 2
  const el = end && flow.scrollTop > 0 ? all.at(-1) : all.filter(x => x.offsetTop <= flow.scrollTop + GAP * 2).at(-1)
  if (el) chosen.value = Number(el.dataset.index)
}
function step(by: number) {
  const next = list.value[list.value.findIndex(x => x.index === current.value) + by]
  if (!next) return
  jump(next.index)
  void nextTick(() => selected()?.focus())
}
</script>

<template>
  <div class="rr">
    <ScoreHead class="rr__top" :sheet="sheet" :rows="rows" />
    <div class="rr__body">
      <nav :aria-label="t('quality.question')">
        <div class="rr__filter">
          <USegmented v-if="filters.length > 1" v-model="view" size="sm" :options="filters" :aria-label="t('quality.range')" />
          <span v-else>{{ t('quality.allOf', { n: rows.length }) }}</span>
        </div>
        <div ref="listEl" class="rr__list" @keydown.up.prevent="step(-1)" @keydown.down.prevent="step(1)">
          <button v-for="x in list" :key="x.index" type="button" :aria-current="x.index === current" @click="jump(x.index)">
            <i>{{ x.index + 1 }}</i><component :is="kindIcon(x.question)" :size="15" /><b>{{ questionTitle(x.question) }}</b><small>{{ x.time }}</small><span v-if="x.cell !== 'wait'" role="img" :class="'c-' + x.cell" :title="x.label" :aria-label="x.label"><component :is="ICONS[x.cell]" :size="15" :class="{ 'is-spin': x.cell === 'run' }" /></span>
          </button>
        </div>
      </nav>
      <div ref="flowEl" class="rr__flow" @scroll.passive="follow">
        <article v-for="x in list" :key="x.index" :data-index="x.index" :class="'is-' + x.cell">
          <div class="rr__ask">
            <header><component :is="kindIcon(x.question)" :size="17" /><h3>{{ x.index + 1 }}<span>{{ questionTitle(x.question) }}</span></h3><small v-if="x.question.difficulty">{{ t('quality.difficulty', { n: x.question.difficulty }) }}</small><button v-if="longAsk.includes(x.index) || longReply.includes(x.index)" type="button" class="rr__more" :aria-expanded="opened.includes(x.index)" @click="toggle(x.index)">{{ t(opened.includes(x.index) ? 'quality.collapse' : 'quality.expand') }}<component :is="opened.includes(x.index) ? ChevronUp : ChevronDown" :size="13" /></button></header>
            <div ref="asks" class="rr__text" :data-index="x.index" :class="{ 'is-open': opened.includes(x.index), 'is-long': longAsk.includes(x.index) }">
              <template v-for="(block, i) in blocksOf(x.question)" :key="i">
                <ul v-if="block.type === 'steps'"><li v-for="line in block.lines" :key="line">{{ line }}</li></ul>
                <pre v-else :class="{ 'rr__data': block.type === 'data' }">{{ block.lines.join('\n') }}</pre>
              </template>
            </div>
          </div>
          <div class="rr__answer">
            <header><UBadge :tone="x.tone">{{ x.label }}</UBadge><em v-if="x.note" :title="x.note">{{ x.note }}</em><small>{{ [x.time, x.tokens].filter(Boolean).join(' · ') }}</small><UIconButton v-if="x.item" size="sm" :label="t(x.item.request ? 'quality.copyRequest' : 'quality.noRequest')" :disabled="!x.item.request" @click="copyRequest(x)"><Copy :size="14" /></UIconButton></header>
            <!-- 上下对齐便于逐位核对 -->
            <dl><dt>{{ t('quality.expected') }}</dt><dd>{{ x.question.expected }}</dd><dt>{{ t('quality.answer') }}</dt><dd :class="'c-' + x.cell">{{ x.answer }}</dd></dl>
            <pre ref="replies" :data-index="x.index" :class="[opened.includes(x.index) ? '' : x.cell === 'run' ? 'is-live' : 'is-cut', { 'is-empty': !x.reply }]" :aria-label="t('quality.reply')">{{ x.reply || (sheet.run ? x.label : t('quality.replyLater')) }}</pre>
          </div>
        </article>
      </div>
    </div>
  </div>
</template>

<style scoped>
.rr { container-type: inline-size; display: flex; flex-direction: column; }
.rr__top { padding: var(--space-4) var(--space-5); }
/* 目录和题目各自滚动 */
.rr__body { flex: 1 0 420px; display: grid; grid-template: minmax(0, 1fr) / 260px minmax(0, 1fr); height: 0; border-top: 1px solid var(--line); }
nav { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--line); } .rr__filter { flex: none; display: flex; align-items: center; height: 48px; padding: 0 var(--space-4) 0 var(--space-5); color: var(--text-2); font-size: var(--text-sm); font-weight: 600; }
.rr__list { flex: 1; min-height: 0; padding: 0 var(--space-2) var(--space-2); overflow: auto; }
.rr__filter :deep(.u-seg__item) { min-width: 0; padding-inline: 6px; white-space: nowrap; }
.rr__list button { display: flex; align-items: center; gap: 8px; width: 100%; height: 36px; padding: 0 10px 0 12px; border: 0; border-radius: var(--radius-md); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; } .rr__list button + button { margin-top: 2px; } .rr__list button:hover { background: var(--surface-hover); } .rr__list button[aria-current=true] { background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); }
.rr__list i { flex: none; width: 20px; color: var(--text-3); font-style: normal; font-variant-numeric: tabular-nums; } .rr__list b { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; } [aria-current=true] b { font-weight: 650; } .rr__list svg { flex: none; color: var(--text-3); } [aria-current=true] > svg { color: var(--accent-text); } .rr__list span svg { color: inherit; } .rr__list span { flex: none; display: inline-flex; color: var(--text-3); }
.rr__body small { flex: none; color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
.rr__flow { position: relative; display: grid; align-content: start; grid-template-columns: minmax(0, 1fr); gap: 12px; min-width: 0; min-height: 0; padding: 12px; background: var(--surface-2); overflow: auto; }
/* 左题右答。未答对的卡片左侧加色边，滚动时容易找到 */
article { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 2fr); padding: 12px 0 14px; border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); } article:is(.is-wrong, .is-error) { box-shadow: inset 3px 0 0 var(--danger); } article.is-void { box-shadow: inset 3px 0 0 var(--warn); }
.rr__ask, .rr__answer { display: grid; align-content: start; gap: 8px; min-width: 0; padding: 0 var(--space-4); } .rr__answer { border-left: 1px solid var(--line); }
/* 限定在题目内，避免影响成绩栏的同名标签 */
article header { display: flex; align-items: center; gap: 8px; min-width: 0; min-height: 28px; } article header svg { flex: none; } article header > svg { color: var(--text-2); } h3 { font-size: var(--text-md); font-weight: 650; } h3 span { margin-left: 8px; }
.rr__answer header small { margin-left: auto; } header em { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--warn); font-size: var(--text-sm); font-style: normal; }
.rr__more { flex: none; display: inline-flex; align-items: center; gap: 3px; margin-left: auto; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; font-size: var(--text-sm); font-weight: 500; cursor: pointer; } .rr__more:hover { text-decoration: underline; }
.rr__text { display: grid; align-content: start; gap: 8px; } .rr__text:not(.is-open) { max-height: 180px; overflow: hidden; } .rr__text.is-long:not(.is-open) { mask-image: linear-gradient(#000 calc(100% - 40px), transparent); }
pre { min-width: 0; margin: 0; font: inherit; line-height: 1.7; white-space: pre-wrap; overflow-wrap: anywhere; }
.rr__data { padding: 10px 12px; border-radius: var(--radius-sm); background: var(--surface-2); font-family: var(--font-mono); font-size: var(--text-sm); }
ul { min-width: 0; margin: 0; padding: 0; list-style: none; columns: 3 230px; column-gap: 24px; } li { break-inside: avoid; padding-left: 1.6em; color: var(--text-2); line-height: 1.7; text-indent: -1.6em; font-variant-numeric: tabular-nums; }
article dl { display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: baseline; gap: 2px 14px; margin: 0; } article dt { color: var(--text-3); font-size: var(--text-sm); font-weight: 500; } article dd { margin: 0; font-size: var(--text-lg); font-weight: 650; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.rr__answer pre { margin-top: 2px; padding-top: 8px; border-top: 1px solid var(--line); color: var(--text-2); } .rr__answer pre.is-empty { color: var(--text-3); }
.is-cut { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 6; line-clamp: 6; overflow: hidden; }
/* 作答中停在末尾，始终看到最新输出 */
.is-live { display: flex; flex-direction: column-reverse; max-height: calc(10.2em + 9px); overflow: auto; }
.rr__body .c-ok { color: var(--ok); } .rr__body :is(.c-wrong, .c-error) { color: var(--danger); } .rr__body .c-void { color: var(--warn); } .rr__list :is(.c-run, .c-hold) { color: var(--accent-text); }
.is-spin { animation: spin 1.1s linear infinite; } @keyframes spin { to { transform: rotate(1turn); } } @media (prefers-reduced-motion: reduce) { .is-spin { animation: none; } }
@container (max-width: 680px) { .rr__body { flex: none; grid-template: none / minmax(0, 1fr); height: auto; } nav { border-right: 0; border-bottom: 1px solid var(--line); } .rr__list { flex: none; max-height: 228px; } .rr__flow { overflow: visible; } article { grid-template-columns: minmax(0, 1fr); row-gap: 12px; } .rr__answer { border-left: 0; } }
</style>
