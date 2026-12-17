<script setup lang="ts" generic="T extends { id: string, label: string, state: BatchState, message?: string, reading?: boolean, readError?: string, active?: boolean }">
import { computed, nextTick, ref, watch } from 'vue'
import { Check, LoaderCircle } from '@lucide/vue'
import { UButton, UCheckbox, USegmented } from '@/ui'
import { formatNumber, t } from '@/i18n'
import type { BatchState } from './batch'

/**
 * 批量操作的结果：在同一弹窗内替换表单显示。
 *  - 顶部一行汇总与进度条；需要提醒的未执行原因、读取失败等以小字显示在汇总下方。
 *  - 「全部」按提交顺序列出每一项，状态在原行更新：等待中 → 处理中（仅正在提交的项）→ 结果；
 *    行不移动、不折叠，执行中窗口高度不变。excluded 是未提交的项（如已是目标状态），列在末尾并注明原因，
 *    使列表总数与所选一致。
 *  - 结束后有待核对、未执行或失败项时默认切到「需处理」，避免大批量时问题项被成功项淹没。
 *    该视图按「待核对 → 待继续提交 / 未执行 → 已结束」分组，待核对组顶部给出一次列表头，各条冲突块
 *    （details 插槽）以紧凑形式与之对齐，列宽由 --cc-columns 统一；对比块只在此视图显示，避免与成功项混排后失去列头。
 *  - 「需处理」的成员与所属分组在切换时固定：勾选后再次提交，项目原地更新状态，不跳组、不消失，直到操作者重新切换。
 * 每项首行为勾选框（仅可再次提交的项）、名称（单行省略）、状态与 meta 插槽（如最新版本时间）；说明与 details 缩进到名称左缘。
 */
const props = defineProps<{ items: T[], selectable?: (item: T) => boolean, selected?: Set<string>, halt?: 'unknown' | 'stopped' | null, compare?: boolean, excluded?: { id: string, label: string, reason: string }[] }>()
const emit = defineEmits<{ toggle: [id: string], chooseConflicts: [] }>()

const ATTENTION: BatchState[] = ['conflict', 'unknown', 'skipped', 'failed']
const SECTIONS = [
  { key: 'review', states: ['conflict', 'unknown'] },
  { key: 'skipped', states: ['skipped'] },
  { key: 'closed', states: ['failed', 'abandoned', 'settled'] },
] as const
const count = (states: BatchState[]) => props.items.filter(item => states.includes(item.state)).length
const running = computed(() => props.items.some(item => item.state === 'pending'))
const total = computed(() => props.items.length)
const done = computed(() => total.value - count(['pending']))
const review = computed(() => count(['conflict', 'unknown']))
const skipped = computed(() => count(['skipped']))
const attention = computed(() => count(ATTENTION))
const reading = computed(() => props.items.some(item => item.reading))
const canChooseConflicts = computed(() => !reading.value && props.items.some(item => item.state === 'conflict' && props.selectable?.(item)))

const filter = ref<'all' | 'attention'>('all')
const membership = ref(new Map<string, string>())
function snapshot() {
  membership.value = new Map(props.items.filter(item => ATTENTION.includes(item.state))
    .map(item => [item.id, SECTIONS.find(section => (section.states as readonly BatchState[]).includes(item.state))!.key]))
}
function setFilter(value: 'all' | 'attention') { if (value === 'attention') snapshot(); filter.value = value }
// 一轮结束后有问题项才自动切到「需处理」；已在该视图时保持原成员，再次提交的项原地更新。
watch(running, (now, before) => {
  if (before && !now && filter.value === 'all' && attention.value) setFilter('attention')
})
const sections = computed(() => SECTIONS.map(section => ({
  key: section.key === 'skipped' ? (props.selectable ? 'resumable' : 'notRun') : section.key,
  items: props.items.filter(item => membership.value.get(item.id) === section.key),
})).filter(section => section.items.length))

const summary = computed(() => {
  const parts = [[t('console.batch.states.success'), count(['success', 'settled'])], [t('console.batch.states.failed'), count(['failed'])],
    [t('console.batch.sections.review'), review.value], [t('console.batch.states.' + (props.selectable ? 'skipped' : 'notRun')), skipped.value],
    [t('console.batch.states.abandoned'), count(['abandoned'])]] as const
  const head = running.value ? t('console.batch.progress', { done: formatNumber(done.value), total: formatNumber(total.value) }) : t('console.batch.finished')
  return [head, ...parts.filter(([, value], i) => i === 0 || value).map(([label, value]) => label + ' ' + formatNumber(value))].join(' · ')
})
const tone = computed(() => running.value ? 'is-running' : attention.value ? 'is-warn' : 'is-ok')
// 只说明未执行项的来由与读取失败；纯结果弹窗没有重提入口，提示回到列表核对。
const hints = computed(() => {
  if (running.value) return []
  if (!props.selectable) return review.value ? [t(count(['unknown']) ? 'console.batch.verify' : 'console.batch.verifyConflict')] : []
  const result: string[] = []
  if (reading.value) result.push(t('console.reconcile.reading'))
  if (skipped.value && props.halt === 'unknown') result.push(t('console.batch.halted', { count: skipped.value }))
  else if (skipped.value && props.halt === 'stopped') result.push(t('console.batch.stoppedHint', { count: skipped.value }))
  if (props.items.some(item => item.readError)) result.push(t('console.batch.readFailed'))
  return result
})
const stateKey = (item: T) => item.state === 'pending' ? (item.active ? 'pending' : 'waiting') : item.state === 'skipped' && !props.selectable ? 'notRun' : item.state
const stateClass = (item: T) => 'is-' + (item.active ? 'active' : item.state)

// 跟随正在提交的项滚动；操作者手动滚动后不再抢占位置，下一轮提交时恢复跟随。
const list = ref<HTMLElement | null>(null)
let follow = true
const stopFollow = () => { follow = false }
watch(running, value => { if (value) follow = true })
watch(() => props.items.find(item => item.active)?.id, async id => {
  if (!id || !follow || filter.value !== 'all') return
  await nextTick()
  list.value?.querySelector(`[data-id="${CSS.escape(id)}"]`)?.scrollIntoView({ block: 'nearest' })
})
</script>

<template>
  <div class="br">
    <div class="br__top">
      <div class="br__sum" :class="tone">
        <LoaderCircle v-if="running" :size="14" class="br__spin" /><Check v-else-if="!attention" :size="14" />
        <span>{{ summary }}</span>
        <USegmented v-if="!running && (attention || filter === 'attention')" class="br__filter" size="sm" :model-value="filter" :options="[{ value: 'all', label: t('console.batch.filterAll', { count: formatNumber(total + (excluded?.length ?? 0)) }) }, { value: 'attention', label: t('console.batch.filterAttention', { count: formatNumber(attention) }) }]" :aria-label="t('console.batch.filterLabel')" @update:model-value="setFilter" />
      </div>
      <div class="br__bar" aria-hidden="true"><i :style="{ width: (total ? done / total * 100 : 100) + '%' }" /></div>
      <p v-for="hint in hints" :key="hint" class="br__hint">{{ hint }}</p>
    </div>

    <div ref="list" class="br__items" :class="{ 'has-check': !!selectable }" @wheel.passive="stopFollow" @touchmove.passive="stopFollow">
      <ul v-if="filter === 'all'">
        <li v-for="item in items" :key="item.id" :data-id="item.id" :class="{ 'is-current': item.active }">
          <div class="br__head">
            <span class="br__label" :title="item.label">{{ item.label }}</span>
            <span class="br__state" :class="stateClass(item)"><LoaderCircle v-if="item.active" :size="12" class="br__spin" />{{ t('console.batch.states.' + stateKey(item)) }}<slot name="meta" :item="item" /></span>
          </div>
          <p v-if="item.state === 'failed' && item.message" class="br__message">{{ item.message }}</p>
        </li>
        <li v-for="item in excluded ?? []" :key="'excluded-' + item.id" class="is-excluded">
          <div class="br__head"><span class="br__label" :title="item.label">{{ item.label }}</span><span class="br__state is-excluded">{{ item.reason }}</span></div>
        </li>
      </ul>

      <template v-else>
        <section v-for="section in sections" :key="section.key">
          <div class="br__section">
            <h5>{{ t('console.batch.sections.' + section.key) }} <span class="mono">{{ section.items.length }}</span></h5>
            <UButton v-if="section.key === 'review' && canChooseConflicts" size="sm" @click="emit('chooseConflicts')">{{ t('console.batch.chooseConflicts') }}</UButton>
          </div>
          <div v-if="section.key === 'review' && compare" class="br__cols"><span>{{ t('console.comparison.field') }}</span><span>{{ t('console.reconcile.latest') }}</span><span /><span>{{ t('console.comparison.draft') }}</span></div>
          <ul>
            <li v-for="item in section.items" :key="item.id" :data-id="item.id">
              <div class="br__head">
                <UCheckbox v-if="selectable?.(item)" :label="item.label" :model-value="!!selected?.has(item.id)" @update:model-value="emit('toggle', item.id)" />
                <span v-else-if="selectable" class="br__gap" />
                <span class="br__label" :title="item.label">{{ item.label }}</span>
                <span class="br__state" :class="stateClass(item)"><LoaderCircle v-if="item.active" :size="12" class="br__spin" />{{ t('console.batch.states.' + stateKey(item)) }}<slot name="meta" :item="item" /></span>
              </div>
              <div class="br__body">
                <p v-if="item.state === 'failed' && item.message" class="br__message">{{ item.message }}</p>
                <p v-else-if="item.state === 'unknown' && selectable" class="br__message">{{ t('console.batch.unknownItem') }}</p>
                <p v-else-if="item.state === 'settled'" class="br__message">{{ t('console.batch.settledItem') }}</p>
                <slot v-if="item.state === 'conflict' || item.state === 'unknown'" name="details" :item="item" />
              </div>
            </li>
          </ul>
        </section>
        <p v-if="!sections.length" class="br__empty">{{ t('console.batch.noAttention') }}</p>
      </template>
    </div>
  </div>
</template>

<style scoped>
.br { display: grid; gap: var(--space-3); font-size: var(--text-sm); }
.br__top { display: grid; gap: 6px; }
.br__sum { display: flex; align-items: center; gap: 6px; min-height: 28px; font-weight: 550; }
.br__sum.is-running { color: var(--text); }
.br__sum.is-ok { color: var(--ok); }
.br__sum.is-warn { color: var(--warn); }
.br__filter { margin-left: auto; }
.br__bar { height: 3px; border-radius: 2px; background: var(--surface-2); overflow: hidden; }
.br__bar i { display: block; height: 100%; background: var(--accent); transition: width var(--dur) var(--ease); }
.br__hint { margin: 0; color: var(--warn); font-size: var(--text-xs); }
/* 列表高度由项数决定、上限 360px；执行中项数不变，所以高度不变。列宽与冲突块共用：配置项固定宽度，两个值列等宽，中间是箭头 */
.br__items { --cc-columns: minmax(0, 9.5rem) minmax(0, 1fr) 20px minmax(0, 1fr); --br-indent: 0px; max-height: 360px; overflow: auto; display: grid; gap: var(--space-3); align-content: start; }
/* 有勾选框时详情缩进到名称左缘：勾选框 16px + 间距 12px */
.br__items.has-check { --br-indent: 28px; }
.br__items ul { margin: 0; padding: 0; list-style: none; }
.br__items li { display: grid; gap: 6px; padding: var(--space-3) 0; border-bottom: 1px solid var(--line); }
.br__items li.is-current { background: color-mix(in srgb, var(--accent) 6%, transparent); }
.br__section { display: flex; align-items: center; justify-content: space-between; gap: var(--space-2); margin: 0; }
.br__section h5 { margin: 0; color: var(--text-2); font-size: var(--text-xs); font-weight: 600; }
.br__cols { display: grid; grid-template-columns: var(--cc-columns); column-gap: var(--space-2); margin-top: var(--space-2); padding: 0 0 var(--space-1) var(--br-indent); border-bottom: 1px solid var(--line); color: var(--text-3); font-size: var(--text-xs); font-weight: 600; }
.br__head { display: flex; align-items: center; gap: var(--space-3); min-width: 0; }
.br__gap { flex: none; width: 16px; }
.br__label { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font-weight: 500; }
.br__state { flex: none; display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; font-size: var(--text-xs); }
.br__body { display: grid; gap: 4px; padding-left: var(--br-indent); }
.br__body:empty { display: none; }
.br__message { margin: 0; color: var(--text-2); font-size: var(--text-xs); overflow-wrap: anywhere; }
.br__items :deep(.cc) { margin: 0; max-height: none; overflow: visible; }
.br__empty { margin: 0; color: var(--text-3); font-size: var(--text-xs); }
/* 状态色：成功与无需变更为正向，版本冲突与结果待确认为警示，只有明确失败用危险色，其余中性 */
.is-success, .is-settled { color: var(--ok); }
.is-failed { color: var(--danger); }
.is-conflict, .is-unknown { color: var(--warn); }
.is-skipped, .is-pending, .is-abandoned, .is-excluded { color: var(--text-3); }
.br__state.is-active { color: var(--text); font-weight: 600; }
li.is-excluded .br__label { color: var(--text-3); }
.br__spin { animation: br-spin 0.9s linear infinite; }
@keyframes br-spin { to { transform: rotate(360deg); } }
</style>
