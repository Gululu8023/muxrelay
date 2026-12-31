<script setup lang="ts">
import { computed } from 'vue'
import { ArrowLeft, ChevronLeft, ChevronRight, RefreshCw } from '@lucide/vue'
import type { Run } from '@/api/modules/quality'
import { t } from '@/i18n'
import { UButton, UIconButton, UProgress } from '@/ui'
import DrawingPrompt from './DrawingPrompt.vue'
import { isActive, troubleOf, type Sheet } from './present'
import ResultDrawing from './ResultDrawing.vue'
import SheetView from './SheetView.vue'
import { useCheck } from './useCheck'

/** 检测记录详情：只用于回看，不改变主页面。题目和回答沿用主页面的版式，对象与检测条件由弹窗标题说明。 */
const props = defineProps<{ run: Run, name: string, at: number, total: number }>()
const emit = defineEmits<{ back: [], step: [by: number], reuse: [run: Run] }>()
const { task, run: read, items, error, reconnecting, load } = useCheck(() => ({ task: props.run.taskId, run: props.run.id }), () => {})
const run = computed(() => read.value ?? props.run), live = computed(() => isActive(run.value)), trouble = computed(() => troubleOf(run.value))
const sheet = computed<Sheet>(() => ({ project: run.value.module, run: run.value, questions: task.value?.plan.questions ?? [], items: items.value }))
const timeouts = computed(() => {
  const value = task.value?.plan.timeouts
  return value ? t('quality.timeouts', { first: value.firstResponseSeconds, idle: value.idleSeconds }) : t('quality.noTimeouts')
})
</script>

<template>
  <div class="qd">
    <nav>
      <UButton size="sm" @click="emit('back')"><ArrowLeft :size="14" />{{ t('quality.backToList') }}</UButton>
      <div class="qd__step"><template v-if="at"><UIconButton size="sm" :label="t('quality.previous')" :disabled="at <= 1" @click="emit('step', -1)"><ChevronLeft :size="16" /></UIconButton><span>{{ at }} / {{ total }}</span><UIconButton size="sm" :label="t('quality.next')" :disabled="at >= total" @click="emit('step', 1)"><ChevronRight :size="16" /></UIconButton></template><em v-if="reconnecting">{{ t('quality.reconnect') }}</em><em v-else-if="trouble">{{ trouble }}</em></div>
      <small v-if="task" class="faint">{{ timeouts }}</small>
      <UButton size="sm" variant="primary" :disabled="live" :title="t('quality.reuseHint')" @click="emit('reuse', run)"><RefreshCw :size="13" />{{ t(run.module === 'drawing' ? 'quality.reusePrompt' : 'quality.reuse') }}</UButton>
    </nav>
    <section :class="{ 'is-bare': run.module === 'drawing' }">
      <UProgress v-if="live" :value="run.completed / run.total * 100" />
      <div v-if="!sheet.questions.length" class="qd__wait"><template v-if="error">{{ error }}<UButton size="sm" @click="load">{{ t('console.retry') }}</UButton></template><template v-else>{{ t('quality.loading') }}</template></div>
      <template v-else-if="run.module === 'drawing'"><DrawingPrompt :prompt="sheet.questions[0]!.prompt" /><ResultDrawing class="qd__view" :sheet="sheet" :name="name" /></template>
      <SheetView v-else class="qd__view" :sheet="sheet" />
    </section>
  </div>
</template>

<style scoped>
.qd { display: grid; grid-template-rows: auto minmax(0, 1fr); gap: 12px; min-height: 0; background: var(--surface); }
nav { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; } .qd__step { display: flex; align-items: center; gap: 6px; margin-right: auto; margin-left: 8px; color: var(--text-2); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
.qd__step em { margin-left: 6px; color: var(--warn); font-style: normal; } .qd__wait { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: var(--text-2); }
section { display: flex; flex-direction: column; min-height: 0; border: 1px solid var(--line); border-radius: var(--radius-md); overflow: hidden; } section.is-bare { --edge: 0px; margin-top: calc(0px - var(--space-3)); border: 0; border-radius: 0; } section > .u-prog { flex: none; height: 3px; border-radius: 0; } .qd__view { flex: 1; min-height: 0; overflow: auto; }
</style>
