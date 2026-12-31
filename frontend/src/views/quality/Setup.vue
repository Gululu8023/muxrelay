<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { Check, Fingerprint, History, Info, LoaderCircle, Search, Square } from '@lucide/vue'
import type { Level, Run } from '@/api/modules/quality'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { t } from '@/i18n'
import { UButton, UInput, USelect } from '@/ui'
import { TOPICS } from './drawing'
import { LEVELS, metaOf, PROJECTS, projectName, providerName } from './present'
import { PARALLEL, type Bench, type Provider } from './useBench'

/** 勾选框进入待测预览，点击账号名退出勾选并查看该账号。 */
const props = defineProps<{ bench: Bench }>()
const emit = defineEmits<{ focus: [run: Run], records: [run?: Run], bank: [] }>()
const b = props.bench, s = b.s
// 题量始终等于屏幕上的题数，改动后换成对应数量的新题目。
const level = computed<Level>({ get: () => b.level, set: value => b.renew(value) })
const parallel = computed({ get: () => String(s.parallel), set: (value) => { s.parallel = Number(value) } })
// 同名模型可能同时存在于两个平台，选中值必须带平台。
const model = computed({
  get: () => s.provider + '/' + s.model,
  set: (value) => { const at = value.indexOf('/'); b.choose(value.slice(0, at) as Provider, value.slice(at + 1)) },
})
const models = computed(() => {
  const list = b.providers.flatMap(provider => b.catalog[provider].models.map(m => ({ value: provider + '/' + m.model, group: provider as string, label: m.upstreamModel === m.model ? m.model : t('quality.mapped', { model: m.model, target: m.upstreamModel }) })))
  return list.length ? list : [{ value: model.value, group: undefined, label: t(b.blocked ? 'quality.noTextModel' : 'quality.loading') }]
})
const efforts = computed(() => ['', ...b.spec?.efforts ?? []].map(value => ({ value, label: value || t('quality.default') })))

const search = ref(''), only = ref<'' | 'picked' | 'busy'>(''), listEl = ref<HTMLElement>()
const busyRows = computed(() => b.rows.filter(x => x.busy))
const list = computed(() => b.rows.filter(x => (only.value === 'picked' ? s.picked.includes(x.id) : only.value === 'busy' ? x.busy : true) && x.name.toLowerCase().includes(search.value.trim().toLowerCase())))
const usable = computed(() => list.value.filter(x => x.ok && !x.busy))
const allPicked = computed(() => usable.value.length > 0 && usable.value.every(x => s.picked.includes(x.id)))
watch(() => [b.marked.length, busyRows.value.length], ([marked, busy]) => { if ((only.value === 'picked' && !marked) || (only.value === 'busy' && !busy)) only.value = '' })
watch(() => s.provider, () => { search.value = ''; only.value = '' })
watch(() => s.front, () => { search.value = ''; only.value = ''; void nextTick(() => listEl.value?.scrollTo({ top: 0 })) })
watch(() => s.account, () => nextTick(() => listEl.value?.querySelector('[aria-current=true]')?.scrollIntoView({ block: 'nearest' })))
/** 勾选多个账号时，同一位置改为显示本批检测量，高度不变。 */
const plan = computed(() => {
  const amount = (n: number) => n ? t(s.project === 'drawing' ? 'quality.drawings' : 'quality.questions', { n }) : '—'
  return [
    { name: t('quality.project'), value: projectName(s.project) },
    { name: t('quality.account'), value: String(b.targets.length) },
    { name: t('quality.perAccount'), value: amount(b.each) },
    { name: t('quality.sum'), value: amount(b.each * b.targets.length) },
  ]
})
const toggle = (id: string) => b.pick(s.picked.includes(id) ? s.picked.filter(x => x !== id) : [...s.picked, id])
function pickAll() { b.pick([...new Set([...s.picked, ...usable.value.map(x => x.id)])]) }
function pickAttention() { b.pick(b.attention.map(x => x.id)); search.value = ''; only.value = '' }
async function visit(x: Bench['overview'][number]) {
  const historical = await b.visit(x.key, x.run)
  if (historical) emit('records', historical)
}
</script>

<template>
  <aside class="qs" :aria-label="t('quality.settings')">
    <header>
      <h2>{{ t('quality.settings') }}</h2>
      <UButton @click="emit('records')"><template #icon><History :size="15" /></template>{{ t('quality.records') }}</UButton>
      <UButton @click="emit('bank')"><template #icon><Fingerprint :size="15" /></template>{{ t('quality.bank') }}</UButton>
    </header>
    <section>
      <h3>{{ t('quality.project') }}</h3>
      <div class="qs__tiles" role="radiogroup" :aria-label="t('quality.project')">
        <button v-for="m in PROJECTS" :key="m.key" type="button" role="radio" class="qs__tile" :aria-checked="s.project === m.key" :title="t(m.use)" @click="b.go(m.key)"><component :is="m.icon" :size="16" /><b>{{ t(m.name) }}</b></button>
      </div>
      <!-- 四个项目都有这一栏，切换时下方不会移动 -->
      <div class="qs__field qs__content"><h3>{{ t('quality.content') }}</h3>
        <USelect v-if="s.project === 'ccfingerprint'" v-model="level" :options="LEVELS.map(value => ({ value, label: t('quality.' + value) }))" :aria-label="t('quality.level')" />
        <USelect v-else-if="s.project === 'drawing'" :model-value="s.topic" :options="TOPICS.map(value => ({ value, label: t('quality.topic.' + value) }))" :aria-label="t('quality.topicLabel')" @update:model-value="b.draw($event)" />
        <p v-else>{{ t(s.project === 'dubias' ? 'quality.fingerprintContent' : 'quality.classicContent') }}</p>
      </div>
    </section>

    <section class="qs__top">
      <div class="qs__field"><h3>{{ t('quality.model') }}</h3>
        <USelect v-model="model" :options="models" :disabled="!b.providers.some(provider => b.catalog[provider].models.length)" :aria-label="t('quality.model')">
          <template #icon><ProviderMark :provider="s.provider" :label="false" :size="15" bare /></template>
          <template #group="{ group }"><ProviderMark :provider="group" :label="false" :size="13" bare />{{ providerName(group) }}</template>
        </USelect>
      </div>
      <div class="qs__duo" :class="{ 'is-one': s.project === 'drawing' }">
        <div class="qs__field"><h3>{{ t('quality.effort') }}</h3><USelect v-model="s.effort" :disabled="efforts.length < 2" :options="efforts" :aria-label="t('quality.effort')" /></div>
        <div v-if="s.project !== 'drawing'" class="qs__field"><h3>{{ t('quality.parallel') }}<i tabindex="0" :title="t('quality.parallelHint')" :aria-label="t('quality.parallelHint')"><Info :size="13" /></i></h3><USelect v-model="parallel" :options="PARALLEL.map(n => ({ value: String(n), label: t('quality.questions', { n }) }))" :aria-label="t('quality.parallel')" /></div>
      </div>
    </section>

    <section class="qs__pick">
      <h3>{{ t('quality.account') }}
        <button v-if="b.marked.length" type="button" class="qs__chip" :aria-pressed="only === 'picked'" :title="t('quality.onlyPicked')" @click="only = only === 'picked' ? '' : 'picked'">{{ t('quality.picked', { n: b.marked.length }) }}</button>
        <button v-if="busyRows.length" type="button" class="qs__chip" :aria-pressed="only === 'busy'" :title="t('quality.onlyBusy')" @click="only = only === 'busy' ? '' : 'busy'">{{ t('quality.busy', { n: busyRows.length }) }}</button>
        <span><button v-if="b.attention.length && !b.selecting" type="button" :title="t('quality.pickAttentionHint')" @click="pickAttention">{{ t('quality.pickAttention') }}</button><button v-if="b.rows.length > 1 && usable.length && !allPicked" type="button" @click="pickAll">{{ t('quality.selectAll') }}</button><button v-if="b.selecting" type="button" @click="b.pick([])">{{ t('quality.selectNone') }}</button></span>
      </h3>
      <UInput v-if="b.rows.length > 8" v-model="search" :placeholder="t('quality.searchAccount')" :aria-label="t('quality.searchAccount')" clearable><template #icon><Search :size="14" /></template></UInput>
      <div ref="listEl" class="qs__list">
        <div v-for="x in list" :key="x.id" class="qs__row" :class="{ 'is-on': !b.selecting && x.id === s.account, 'is-off': !x.ok }">
          <span v-if="x.busy" class="qs__check" :title="t('quality.busyHint')"><LoaderCircle :size="15" class="is-spin" /></span>
          <button v-else type="button" role="checkbox" class="qs__check" :aria-checked="x.ok && s.picked.includes(x.id)" :aria-label="t('quality.pick', { name: x.name })" :disabled="!x.ok" @click="toggle(x.id)"><span class="qs__box"><Check v-if="x.ok && s.picked.includes(x.id)" :size="12" :stroke-width="3" /></span></button>
          <button type="button" class="qs__open" :aria-current="!b.selecting && x.id === s.account" :title="b.selecting ? t('quality.viewAccount') : undefined" :disabled="!x.ok" @click="b.view(x.id)">
            <b :title="x.name">{{ x.name }}</b>
            <small v-if="!x.ok">{{ t('quality.unsupported') }}</small>
            <template v-else-if="x.result"><small>{{ x.result.score }}</small><em :class="'t-' + x.result.tone">{{ x.result.label }}</em></template>
            <small v-else-if="b.settled">{{ t('quality.untested') }}</small>
          </button>
        </div>
        <p v-if="!list.length">{{ t(b.rows.length ? 'quality.noAccount' : b.blocked ? 'quality.noEligible' : 'quality.loading') }}</p>
      </div>
    </section>

    <section v-if="b.selecting || b.viewed" class="qs__recent">
      <template v-if="b.selecting">
        <h3>{{ t('quality.thisBatch') }}</h3>
        <p v-for="x in plan" :key="x.name"><b>{{ x.name }}</b><span>{{ x.value }}</span></p>
      </template>
      <template v-else>
        <h3>{{ t('quality.latest') }}<span><button v-if="b.recentError" type="button" :title="b.recentError" @click="b.readRecent()">{{ t('console.retry') }}</button><small v-else :title="s.model">{{ s.model }}</small></span></h3>
        <button v-for="x in b.overview" :key="x.key" type="button" :title="x.run && metaOf(x.run)" @click="visit(x)">
          <b>{{ x.name }}</b>
          <template v-if="x.result"><small>{{ x.result.score }}</small><em :class="'t-' + x.result.tone">{{ x.result.label }}</em></template>
          <small v-else>{{ b.recentReady ? t('quality.untested') : '—' }}</small>
        </button>
      </template>
    </section>

    <footer v-if="b.batches.length" class="qs__live">
      <div v-for="x in b.batches" :key="x.id"><button type="button" :title="t('quality.viewBatch')" @click="emit('focus', x.run)"><LoaderCircle :size="14" class="is-spin" /><b>{{ x.names }}</b><span>{{ x.text }}</span></button><button type="button" class="qs__stop" :disabled="b.stopping.includes(x.id)" @click="b.stop(x.id)"><Square :size="11" />{{ t('quality.stopShort') }}</button></div>
    </footer>
  </aside>
</template>

<style scoped>
.qs { display: flex; flex-direction: column; min-width: 0; min-height: 0; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-1); }
/* 与右侧结果卡片的头部同高，两边的标题和分隔线保持水平 */
header { flex: none; display: flex; align-items: center; gap: 8px; min-height: 68px; padding: 10px var(--space-4); } h2 { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--fs-title); font-weight: 700; }
section { flex: none; padding: var(--space-4); } header + section, section + section, footer { border-top: 1px solid var(--line); }
.qs__content { margin-top: 14px; } .qs__content p { display: flex; align-items: center; height: var(--control-h); padding: 0 var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); color: var(--text-2); } .qs__duo.is-one { grid-template-columns: minmax(0, 1fr); }
.qs__top { display: grid; gap: 14px; } .qs__duo { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; } .qs__field { display: grid; min-width: 0; }
h3 { display: flex; align-items: center; gap: 6px; min-height: 20px; margin-bottom: 8px; font-size: var(--text-md); font-weight: 650; } h3 i { display: inline-flex; color: var(--text-3); cursor: pointer; } h3 i:hover { color: var(--text-2); } h3 > span { display: flex; gap: 12px; margin-left: auto; }
h3 button { flex: none; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; font-size: var(--text-sm); font-weight: 500; white-space: nowrap; cursor: pointer; } h3 button:hover { text-decoration: underline; }
h3 .qs__chip { height: 20px; padding: 0 8px; border-radius: var(--radius-pill); background: var(--accent-soft); font-size: var(--text-xs); font-weight: 600; } h3 .qs__chip:hover { text-decoration: none; } .qs__chip[aria-pressed=true] { background: var(--accent); color: var(--accent-contrast); }
/* 其他区域高度固定，账号列表占用剩余空间，空间不足时进行中的批次先收缩并滚动 */
.qs__pick { flex: 1; display: flex; flex-direction: column; min-height: 130px; padding-bottom: 8px; }
.qs__list { flex: 1; min-height: 0; margin: 8px -8px 0; overflow: auto; } .qs__list p { padding: 28px 0; color: var(--text-3); text-align: center; }
.qs__row { display: flex; align-items: center; height: 36px; border-radius: var(--radius-md); } .qs__row + .qs__row { margin-top: 2px; } .qs__row:hover:not(.is-off) { background: var(--surface-hover); } .qs__row.is-on, .qs__row.is-on:hover { background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); }
.qs__check { flex: none; display: grid; place-items: center; width: 36px; height: 100%; padding: 0; border: 0; background: none; color: var(--accent-text); cursor: pointer; } span.qs__check { cursor: default; } .qs__check:hover:enabled .qs__box { border-color: var(--accent); } .qs__check:disabled { opacity: .5; cursor: not-allowed; }
.qs__open { flex: 1; display: flex; align-items: center; gap: 8px; min-width: 0; height: 100%; padding: 0 10px 0 0; border: 0; background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; } .qs__open:disabled { color: var(--text-3); cursor: not-allowed; }
.qs__open b { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; } .is-on .qs__open b { font-weight: 650; } .qs__open small { color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; white-space: nowrap; } .qs__open em { min-width: 56px; font-size: var(--text-sm); font-style: normal; font-weight: 550; text-align: right; white-space: nowrap; }
.qs__recent { padding-bottom: 10px; } .qs__recent h3 { margin-bottom: 4px; } .qs__recent h3 > span { min-width: 0; } .qs__recent h3 small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-3); font-size: var(--text-sm); font-weight: 400; }
.qs__recent > :is(p, button) { display: flex; align-items: center; gap: 8px; width: calc(100% + 16px); height: 28px; margin: 0 -8px; padding: 0 8px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text); font: inherit; font-size: var(--text-sm); text-align: left; } .qs__recent > button { cursor: pointer; } .qs__recent > button:hover { background: var(--surface-hover); }
.qs__recent > * > b { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); font-weight: 500; } .qs__recent > button > small { color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; } .qs__recent em { font-style: normal; font-weight: 550; white-space: nowrap; } .qs__recent p span { font-weight: 550; font-variant-numeric: tabular-nums; }
.t-ok { color: var(--ok); } .t-warn { color: var(--warn); } .t-danger { color: var(--danger); } .t-info { color: var(--info); } .t-accent { color: var(--accent-text); } .t-neutral { color: var(--text-3); }
.qs__box { display: grid; place-items: center; flex: none; width: 16px; height: 16px; border: 1.5px solid var(--line-strong); border-radius: 5px; background: var(--surface); color: var(--accent-contrast); } [aria-checked=true] > .qs__box { background: var(--accent); border-color: var(--accent); }
.qs__live { flex: 0 1 auto; display: grid; gap: 4px; min-height: 51px; max-height: 160px; padding: 8px; overflow: auto; } .qs__live > div { display: flex; border-radius: var(--radius-md); background: var(--accent-soft); } .qs__live button { display: flex; align-items: center; gap: 7px; height: 34px; padding: 0 10px; border: 0; background: none; color: var(--accent-text); font: inherit; font-size: var(--text-sm); cursor: pointer; } .qs__live button:first-child { flex: 1; min-width: 0; } .qs__live svg { flex: none; } .qs__live b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; } .qs__live span { flex: none; color: var(--text-2); font-variant-numeric: tabular-nums; } .qs__live .qs__stop { flex: none; color: var(--text-2); font-weight: 600; } .qs__stop:disabled { opacity: .5; cursor: not-allowed; } .qs__stop:hover:enabled { color: var(--danger); }
.qs__tiles { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; } .qs__tile { display: flex; align-items: center; gap: 8px; min-width: 0; height: 38px; padding: 0 10px; border: 1px solid var(--line); border-radius: var(--radius-md); background: none; color: var(--text); font: inherit; cursor: pointer; } .qs__tile:hover { border-color: var(--line-strong); background: var(--surface-hover); } .qs__tile[aria-checked=true], .qs__tile[aria-checked=true]:hover { border-color: var(--accent); background: var(--accent-soft); }
.qs__tile b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; } .qs__tile svg { flex: none; color: var(--text-3); } .qs__tile[aria-checked=true] :is(svg, b) { color: var(--accent-text); }
.is-spin { animation: spin 1.1s linear infinite; } @keyframes spin { to { transform: rotate(1turn); } } @media (prefers-reduced-motion: reduce) { .is-spin { animation: none; } }
@media (max-width: 860px) { .qs__list { flex: none; height: 240px; } }
</style>
