<script setup lang="ts">
import { computed, ref } from 'vue'
import { Fingerprint, Play, RefreshCw, Square } from '@lucide/vue'
import { t, formatNumber } from '@/i18n'
import { UButton, UEmpty, UProgress } from '@/ui'
import type { Run } from '@/api/modules/quality'
import ComparePicker from './ComparePicker.vue'
import DrawingPrompt from './DrawingPrompt.vue'
import Others from './Others.vue'
import { batchOf, conditionOf, isActive, metaOf, projectName, troubleOf } from './present'
import ResultDrawing from './ResultDrawing.vue'
import SheetView from './SheetView.vue'
import type { Bench } from './useBench'

/** 题目和结果共用同一版式：检测前显示待检测的题目，开始后在原位填入回答。开始检测时使用的就是这里显示的题目。 */
const props = defineProps<{ bench: Bench }>()
const emit = defineEmits<{ recover: [], focus: [run: Run] }>()
const b = props.bench, s = b.s
const run = computed(() => b.sheet.run), live = computed(() => !!run.value && isActive(run.value))
/** 头部直接显示进度和停止按钮的检测，其余进行中的检测收进「其他检测」。 */
const tracked = computed(() => live.value && !b.comparing && !b.blocked ? run.value : undefined)
const elsewhere = computed(() => b.batches.filter(x => x.id !== tracked.value?.taskId))
const progress = computed(() => { const r = tracked.value; return !r ? '' : r.status === 'queued' ? t('quality.queued') : `${r.completed}/${r.total}` })
/** 文案固定四个字，按钮宽度不随状态变化。数量只在悬停时说明，已选账号数见左侧。 */
const action = computed(() => t(b.selecting ? 'quality.startPicked' : b.repeats ? 'quality.again' : 'quality.start'))
const cost = computed(() => {
  if (b.problem) return b.problem
  const n = b.targets.length, total = formatNumber(b.each * n)
  return t(s.project === 'drawing' ? 'quality.costDrawing' : n > 1 ? 'quality.costMany' : 'quality.cost', { accounts: n, total })
})
/** 优先说明为什么不能开始，其次是本次检测的问题和会影响结果的设置。 */
const note = computed<{ text: string, warn: boolean } | undefined>(() => {
  if (b.comparing || b.blocked) return undefined
  if (b.reconnecting && live.value) return { text: t('quality.reconnect'), warn: true }
  if (live.value) return undefined
  if (b.problem) return { text: b.problem, warn: !!b.error || b.settled }
  if (s.project === 'dubias' && b.spec && !b.spec.listed) return { text: t(run.value ? 'quality.unlistedRepeat' : 'quality.unlistedWarn'), warn: true }
  if (b.selecting) return { text: t(s.reused ? 'quality.reused' : s.project === 'drawing' ? 'quality.samePrompt' : 'quality.sameQuestions'), warn: false }
  const trouble = run.value && troubleOf(run.value)
  if (trouble) return { text: trouble, warn: true }
  return b.differs ? { text: t('quality.differs'), warn: true } : undefined
})
const picker = ref<InstanceType<typeof ComparePicker>>()
// 对比时标题说明整组作品，不再指向单个账号
const title = computed(() => b.selecting ? t('quality.batchTitle', { n: b.targets.length }) : b.comparing ? t('quality.compareTitle') : b.viewed?.name || t('quality.title'))
const planned = computed(() => s.model ? conditionOf(s.model, b.spec?.upstreamModel ?? s.model, s.effort) : '')
// 有记录时显示当时的检测条件，不随左侧选择变化；没有记录时显示即将使用的条件。
const about = computed(() => {
  if (b.selecting) {
    const content = s.project === 'drawing' ? t('quality.topic.' + s.topic) : s.project === 'ccfingerprint' ? t('quality.' + s.level) : ''
    return [projectName(s.project), content, planned.value].filter(Boolean).join(' · ')
  }
  if (b.comparing) return s.model + ' · ' + t('quality.topic.' + s.topic)
  if (run.value) return metaOf(run.value)
  if (!b.viewed) return ''
  return [planned.value, b.settled ? t(s.reused ? 'quality.reused' : b.last ? 'quality.renewed' : 'quality.untestedLong') : ''].filter(Boolean).join(' · ')
})
</script>

<template>
  <section class="qv" :aria-label="t('quality.result')">
    <header>
      <div class="qv__who"><h2>{{ title }}</h2><p :title="about">{{ about }}<button v-if="!b.comparing && !run && b.last" type="button" @click="b.restore()">{{ t('quality.restore') }}</button><em v-if="note" :class="{ 'is-warn': note.warn }">{{ note.text }}</em></p></div>
      <Others v-if="elsewhere.length" :bench="b" :batches="elsewhere" @focus="emit('focus', $event)" />
      <template v-if="s.project === 'drawing'">
        <UButton v-if="!b.selecting && !b.comparing && s.versus.length > 1" @click="s.compare = true">{{ t('quality.compareBack') }}</UButton>
        <ComparePicker v-else-if="b.others || b.comparing" ref="picker" :bench="b" />
        <UButton v-if="b.comparing" @click="b.leave()">{{ t('quality.compareLeave') }}</UButton>
      </template>
      <UButton v-else-if="b.error && b.sheet.questions.length && !b.blocked" :title="b.error" @click="b.reload()"><RefreshCw :size="15" />{{ t('console.retry') }}</UButton>
      <UButton v-else-if="!live && !b.blocked" :title="t('quality.renewHint')" :disabled="!b.settled || b.starting" @click="b.renew()"><RefreshCw :size="15" />{{ t('quality.renew') }}</UButton>
      <UButton v-if="b.pending && (!b.starting || b.resolving)" :loading="b.resolving" :title="t('quality.pendingSubmission')" @click="emit('recover')">{{ t('quality.resolve') }}</UButton>
      <span v-if="tracked" class="qv__count">{{ progress }}</span>
      <UButton v-if="tracked" variant="danger" :title="batchOf(tracked).label" :loading="b.stopping.includes(tracked.taskId)" @click="b.stop(tracked)"><template #icon><Square :size="14" /></template>{{ t('quality.stop') }}</UButton>
      <UButton v-else-if="!b.comparing && !b.blocked && (!b.pending || (b.starting && !b.resolving))" variant="primary" :disabled="!!b.problem" :loading="b.starting" :title="cost" @click="b.start()"><template #icon><Play :size="14" /></template>{{ action }}</UButton>
    </header>
    <div class="qv__line"><UProgress v-if="tracked" :class="{ 'is-flowing': tracked.status === 'running' }" :value="tracked.completed / tracked.total * 100" :aria-label="t('quality.running')" /></div>
    <div v-if="b.blocked" class="qv__wait"><UEmpty :title="b.blocked.title" :hint="b.blocked.hint"><template #icon><Fingerprint :size="22" /></template><template #action><UButton size="sm" @click="b.reload()">{{ t('quality.reload') }}</UButton></template></UEmpty></div>
    <template v-else-if="s.project === 'drawing'">
      <DrawingPrompt :prompt="b.prompt" :bench="b" />
      <div v-if="b.error" role="alert">{{ b.error }} <UButton size="sm" @click="b.reload()">{{ t('console.retry') }}</UButton></div>
      <ResultDrawing class="qv__view" :sheet="b.sheet" :name="b.viewed?.name ?? ''" :works="b.comparing ? b.versus : undefined" :others="b.others" @select="b.enlarge($event)" @remove="b.toggleVersus($event)" @compare="s.versus.length > 1 ? s.compare = true : picker?.show()" />
    </template>
    <SheetView v-else-if="b.sheet.questions.length" :key="s.project + (run?.id ?? 'draft')" class="qv__view" :sheet="b.sheet" />
    <div v-else class="qv__wait"><template v-if="b.error">{{ b.error }}<UButton size="sm" @click="b.reload()">{{ t('console.retry') }}</UButton></template><template v-else>{{ t('quality.loading') }}</template></div>
  </section>
</template>

<style scoped>
.qv { display: flex; flex-direction: column; min-width: 0; min-height: 0; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-1); overflow: hidden; }
header { flex: none; display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px 10px; min-height: 68px; padding: 10px var(--space-5); } .qv__who { flex: 1 1 200px; min-width: 0; } h2 { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--fs-title); font-weight: 700; } p { margin-top: 2px; color: var(--text-2); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
p em { margin-left: 10px; font-style: normal; } p em.is-warn { color: var(--warn); }
p button { margin-left: 10px; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; font-weight: 550; cursor: pointer; } p button:hover { text-decoration: underline; }
/* 进度条底边与分割线对齐，向上浮在头部留白处，不占布局高度。刚开始时也保留一小段，以免看起来只是一条灰线 */
.qv__line { position: relative; flex: none; height: 1px; background: var(--line); } .qv__line .u-prog { position: absolute; inset: auto 0 0; height: 4px; border-radius: 0; } .qv__line :deep(.u-prog__fill) { min-width: 16px; border-radius: 0 var(--radius-pill) var(--radius-pill) 0; }
/* 高光只表示检测仍在运行，不代表进度，排队时不显示 */
.qv__line .is-flowing::after { content: ''; position: absolute; inset: 0 auto 0 0; width: 30%; background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--surface) 65%, var(--accent)), transparent); opacity: .7; animation: flow 2.4s linear infinite; } @keyframes flow { from { transform: translateX(-100%); } to { transform: translateX(334%); } } @media (prefers-reduced-motion: reduce) { .qv__line .is-flowing::after { display: none; } }
.qv__count { color: var(--text-2); font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
.qv__view { flex: 1; min-height: 0; overflow: auto; }
.qv__wait { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: var(--space-5); color: var(--text-2); }
@media (max-width: 860px) { .qv { min-height: 620px; } }
</style>
