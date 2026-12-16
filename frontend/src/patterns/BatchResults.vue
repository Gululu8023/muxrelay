<script setup lang="ts" generic="T extends { id: string, label: string, state: BatchState, message?: string, reading?: boolean, readError?: string }">
import { computed } from 'vue'
import { ChevronRight } from '@lucide/vue'
import { UButton, UCheckbox, UNotice } from '@/ui'
import { t } from '@/i18n'
import type { BatchState } from './batch'

/**
 * 批量操作的结果：在同一弹窗内替换表单显示，只逐条列出未成功的项，成功项只计数，避免大批量时淹没待处理项。
 * 未成功的项按「待核对 → 待继续提交 → 已结束」分组，纯结果弹窗没有重提入口，跳过项标为「未执行」；
 * 成功项收在最后的「已成功」折叠组里，默认折叠，需要时展开查看。
 * 每项首行为勾选框（仅可再次提交的项）、名称（单行省略）、状态与 meta 插槽（如最新版本时间）；
 * 其下的说明与 details 插槽（冲突块）缩进到名称左缘。compare 为真时在待核对分组顶部给出一次列表头，
 * 各条冲突块以紧凑形式（无表头）与之对齐，列宽由 --cc-columns 统一。
 * 顶部提示只说明未执行项的来由（halt）与读取失败；全部成功才提示完成，部分未完成时单独说明。
 */
const props = defineProps<{ items: T[], selectable?: (item: T) => boolean, selected?: Set<string>, halt?: 'unknown' | 'stopped' | null, compare?: boolean }>()
const emit = defineEmits<{ toggle: [id: string], chooseConflicts: [] }>()
const sections = computed(() => ([
  { key: 'review', states: ['conflict', 'unknown'] },
  { key: props.selectable ? 'resumable' : 'notRun', states: ['skipped'] },
  { key: 'closed', states: ['failed', 'abandoned', 'settled'] },
  { key: 'pending', states: ['pending'] },
] as const).map(section => ({ key: section.key, items: props.items.filter(item => (section.states as readonly BatchState[]).includes(item.state)) })).filter(section => section.items.length))
const succeeded = computed(() => props.items.filter(item => item.state === 'success'))
const review = computed(() => props.items.filter(item => item.state === 'conflict' || item.state === 'unknown'))
const skipped = computed(() => props.items.filter(item => item.state === 'skipped').length)
const reading = computed(() => review.value.some(item => item.reading))
const canChooseConflicts = computed(() => !reading.value && review.value.some(item => item.state === 'conflict' && props.selectable?.(item)))
const hints = computed(() => {
  if (props.items.some(item => item.state === 'pending') || (!review.value.length && !skipped.value)) return []
  // 启停、删除、重置密钥等只展示结果，须回到列表核对，弹窗内没有回读和重提入口。
  if (!props.selectable) return review.value.length ? [t(review.value.some(item => item.state === 'unknown') ? 'console.batch.verify' : 'console.batch.verifyConflict')] : []
  if (reading.value) return [t('console.reconcile.reading')]
  const result: string[] = []
  if (skipped.value && props.halt === 'unknown') result.push(t('console.batch.halted', { count: skipped.value }))
  else if (skipped.value && props.halt === 'stopped') result.push(t('console.batch.stoppedHint', { count: skipped.value }))
  if (review.value.some(item => item.readError)) result.push(t('console.batch.readFailed'))
  return result
})
const settledStates: BatchState[] = ['success', 'settled']
const ended = computed(() => !props.items.some(item => ['pending', 'conflict', 'unknown', 'skipped'].includes(item.state)))
const allDone = computed(() => ended.value && props.items.every(item => settledStates.includes(item.state)))
</script>

<template>
  <div class="br">
    <UNotice v-if="hints.length" tone="warn"><span v-for="hint in hints" :key="hint" class="br__hint">{{ hint }}</span></UNotice>
    <UNotice v-else-if="allDone" tone="ok">{{ t('console.batch.done') }}</UNotice>
    <UNotice v-else-if="ended" tone="info">{{ t('console.batch.partial') }}</UNotice>
    <div v-if="sections.length || succeeded.length" class="br__items" :class="{ 'has-check': !!selectable }">
      <section v-for="section in sections" :key="section.key">
        <div class="br__section">
          <h5>{{ t('console.batch.sections.' + section.key) }} <span class="mono">{{ section.items.length }}</span></h5>
          <UButton v-if="section.key === 'review' && canChooseConflicts" size="sm" @click="emit('chooseConflicts')">{{ t('console.batch.chooseConflicts') }}</UButton>
        </div>
        <div v-if="section.key === 'review' && compare" class="br__cols"><span>{{ t('console.comparison.field') }}</span><span>{{ t('console.reconcile.latest') }}</span><span /><span>{{ t('console.comparison.draft') }}</span></div>
        <ul>
          <li v-for="item in section.items" :key="item.id">
            <div class="br__head">
              <UCheckbox v-if="selectable?.(item)" :label="item.label" :model-value="!!selected?.has(item.id)" @update:model-value="emit('toggle', item.id)" />
              <span class="br__label" :title="item.label">{{ item.label }}</span>
              <span class="br__state" :class="'is-' + item.state">{{ t('console.batch.states.' + (item.state === 'skipped' && !selectable ? 'notRun' : item.state)) }}<slot name="meta" :item="item" /></span>
            </div>
            <div class="br__body">
              <p v-if="item.state === 'failed' && item.message" class="br__message">{{ item.message }}</p>
              <p v-else-if="item.state === 'unknown' && selectable" class="br__message">{{ t('console.batch.unknownItem') }}</p>
              <p v-else-if="item.state === 'settled'" class="br__message">{{ t('console.batch.settledItem') }}</p>
              <slot name="details" :item="item" />
            </div>
          </li>
        </ul>
      </section>
      <details v-if="succeeded.length" class="br__fold">
        <summary class="br__section"><h5><ChevronRight :size="13" class="br__chev" />{{ t('console.batch.sections.success') }} <span class="mono">{{ succeeded.length }}</span></h5></summary>
        <ul>
          <li v-for="item in succeeded" :key="item.id"><div class="br__head is-plain"><span class="br__label" :title="item.label">{{ item.label }}</span><span class="br__state is-success">{{ t('console.batch.states.success') }}</span></div></li>
        </ul>
      </details>
    </div>
  </div>
</template>

<style scoped>
.br { display: grid; gap: var(--space-3); font-size: var(--text-sm); }
.br__hint { display: block; }
/* 列宽与冲突块共用：配置项固定宽度，两个值列等宽，中间是箭头 */
.br__items { --cc-columns: minmax(0, 9.5rem) minmax(0, 1fr) 20px minmax(0, 1fr); --br-indent: 0px; max-height: 360px; overflow: auto; display: grid; gap: var(--space-3); }
/* 有勾选框时详情缩进到名称左缘：勾选框 16px + 间距 12px */
.br__items.has-check { --br-indent: 28px; }
.br__items ul { margin: 0; padding: 0; list-style: none; }
.br__section { display: flex; align-items: center; justify-content: space-between; gap: var(--space-2); margin: 0; }
.br__section h5 { margin: 0; color: var(--text-2); font-size: var(--text-xs); font-weight: 600; }
/* 已成功折叠组：标题与其他分组同样式，前加展开箭头；列表项无勾选框，名称缩进与上方各项对齐 */
.br__fold summary { cursor: pointer; list-style: none; }
.br__fold summary::-webkit-details-marker { display: none; }
.br__fold h5 { display: inline-flex; align-items: center; gap: 4px; }
.br__chev { transition: transform var(--dur-fast) var(--ease); }
.br__fold[open] .br__chev { transform: rotate(90deg); }
.br__head.is-plain { padding-left: var(--br-indent); }
.br__cols { display: grid; grid-template-columns: var(--cc-columns); column-gap: var(--space-2); margin-top: var(--space-2); padding: 0 0 var(--space-1) var(--br-indent); border-bottom: 1px solid var(--line); color: var(--text-3); font-size: var(--text-xs); font-weight: 600; }
.br__items li { display: grid; gap: 6px; padding: var(--space-3) 0; border-bottom: 1px solid var(--line); }
.br__head { display: flex; align-items: center; gap: var(--space-3); min-width: 0; }
.br__label { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font-weight: 500; }
.br__state { flex: none; white-space: nowrap; font-size: var(--text-xs); }
.br__body { display: grid; gap: 4px; padding-left: var(--br-indent); }
.br__body:empty { display: none; }
.br__message { margin: 0; color: var(--text-2); font-size: var(--text-xs); overflow-wrap: anywhere; }
.br__items :deep(.cc) { margin: 0; max-height: none; overflow: visible; }
/* 状态色：成功与无需变更为正向，版本冲突与结果待确认为警示，只有明确失败用危险色，其余中性 */
.is-success, .is-settled { color: var(--ok); }
.is-failed { color: var(--danger); }
.is-conflict, .is-unknown { color: var(--warn); }
.is-skipped, .is-pending, .is-abandoned { color: var(--text-3); }
</style>
