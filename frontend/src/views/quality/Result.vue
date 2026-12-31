<script setup lang="ts">
import { computed, ref } from 'vue'
import { Fingerprint, RefreshCw, Square } from '@lucide/vue'
import { t, formatNumber } from '@/i18n'
import { UButton, UEmpty, UProgress } from '@/ui'
import ComparePicker from './ComparePicker.vue'
import DrawingPrompt from './DrawingPrompt.vue'
import { isActive, metaOf, projectName, troubleOf } from './present'
import ResultDrawing from './ResultDrawing.vue'
import SheetView from './SheetView.vue'
import type { Bench } from './useBench'

/** 题目和结果共用同一版式：检测前显示待检测的题目，开始后在原位填入回答。开始检测时使用的就是这里显示的题目。 */
const props = defineProps<{ bench: Bench }>()
const emit = defineEmits<{ recover: [] }>()
const b = props.bench, s = b.s
const run = computed(() => b.sheet.run), live = computed(() => !!run.value && isActive(run.value))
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
const about = computed(() => {
  if (b.selecting) {
    const content = s.project === 'drawing' ? t('quality.topic.' + s.topic) : s.project === 'ccfingerprint' ? t('quality.' + s.level) : ''
    return [projectName(s.project), content, s.model, s.effort || t('quality.default')].filter(Boolean).join(' · ')
  }
  if (b.comparing) return s.model + ' · ' + t('quality.topic.' + s.topic)
  if (run.value) return metaOf(run.value)
  return b.settled && b.viewed ? t(s.reused ? 'quality.reused' : b.last ? 'quality.renewed' : 'quality.untestedLong') : ''
})
</script>

<template>
  <section class="qv" :aria-label="t('quality.result')">
    <header>
      <div class="qv__who"><h2>{{ title }}</h2><p :title="about">{{ about }}<button v-if="!b.comparing && !run && b.last" type="button" @click="b.restore()">{{ t('quality.restore') }}</button><em v-if="note" :class="{ 'is-warn': note.warn }">{{ note.text }}</em></p></div>
      <template v-if="s.project === 'drawing'">
        <UButton v-if="!b.selecting && !b.comparing && s.versus.length > 1" @click="s.compare = true">{{ t('quality.compareBack') }}</UButton>
        <ComparePicker v-else-if="b.others || b.comparing" ref="picker" :bench="b" />
        <UButton v-if="b.comparing" @click="b.leave()">{{ t('quality.compareLeave') }}</UButton>
      </template>
      <UButton v-else-if="b.error && b.sheet.questions.length && !b.blocked" :title="b.error" @click="b.reload()"><RefreshCw :size="15" />{{ t('console.retry') }}</UButton>
      <UButton v-else-if="!live && !b.blocked" :title="t('quality.renewHint')" :disabled="!b.settled || b.starting" @click="b.renew()"><RefreshCw :size="15" />{{ t('quality.renew') }}</UButton>
      <UButton v-if="b.pending && (!b.starting || b.resolving)" :loading="b.resolving" :title="t('quality.pendingSubmission')" @click="emit('recover')">{{ t('quality.resolve') }}</UButton>
      <UButton v-if="!b.comparing && !b.blocked && live" :loading="b.stopping.includes(run!.taskId)" @click="b.stop(run!.taskId)"><Square :size="12" />{{ t('quality.stop') }}</UButton>
      <UButton v-else-if="!b.comparing && !b.blocked && (!b.pending || (b.starting && !b.resolving))" variant="primary" :disabled="!!b.problem" :loading="b.starting" :title="cost" @click="b.start()">{{ action }}</UButton>
    </header>
    <div class="qv__line"><UProgress v-if="live" :value="run!.completed / run!.total * 100" /></div>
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
.qv__line { flex: none; height: 3px; border-top: 1px solid var(--line); } .qv__line .u-prog { height: 3px; margin-top: -1px; border-radius: 0; }
.qv__view { flex: 1; min-height: 0; overflow: auto; }
.qv__wait { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: var(--space-5); color: var(--text-2); }
@media (max-width: 860px) { .qv { min-height: 620px; } }
</style>
