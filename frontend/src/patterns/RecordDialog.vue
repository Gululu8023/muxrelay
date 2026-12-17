<script setup lang="ts">
import { ChevronLeft, ChevronRight } from '@lucide/vue'
import { UButton, UDialog } from '@/ui'
import { t } from '@/i18n'

/**
 * 记录详情弹窗：请求、审计、审查记录、学习候选、Key 持有者端记录等「一次读一条」的详情统一使用。
 *  - 结构：顶部摘要条（summary，关键数字）+ 标签栏（tabs）+ 当前标签内容（main）。
 *    各部分长短悬殊时分页而不并排，避免一栏很长、另一栏大片空白；摘要条与标签栏吸顶，
 *    窗口高度稳定，翻条时调用方在新详情就绪后一起更新 recordKey 和内容，刷新同一条保留阅读位置。
 *  - 头部有「上一条 / 下一条」，在当前列表的筛选结果内连续查看，不用关了再开
 *  - 详情里不做跳转：排查需要的事实直接内联显示，标识点击即可复制
 *  - top：从另一个详情就地打开时叠在上层，Esc 只关闭上层
 *  - 内容少、无需分页的详情（如审计日志）可传 size="lg" 且不提供 summary / tabs，只用翻条头部与 main
 *  - 需要人工处置的详情（如审查记录核查）可不用 tabs，main 按固定顺序单栏展示依据，处置动作统一放在 footer，翻条时位置不变
 *  - 需要对照依据编辑的详情（如规则候选）不用 summary / tabs，main 内左栏依据、右栏表单并排，避免来回切换
 */
withDefaults(defineProps<{ open: boolean, title: string, subtitle?: string, index: number, total: number, busy?: boolean, size?: 'lg' | 'xl', top?: boolean, recordKey?: string | number | null }>(), { size: 'xl' })
const emit = defineEmits<{ close: [], prev: [], next: [] }>()
</script>

<template>
  <UDialog :open="open" :title="title" :description="subtitle" :size="size" :top="top" stable :scroll-key="recordKey" @close="emit('close')">
    <template #title-extra><slot name="status" /></template>
    <template #head-actions>
      <div class="rd__nav">
        <UButton size="sm" variant="ghost" :disabled="busy || index <= 0" :aria-label="t('console.previousRecord')" @click="emit('prev')"><template #icon><ChevronLeft :size="14" /></template>{{ t('console.previousRecord') }}</UButton>
        <span class="rd__pos num faint">{{ index + 1 }} / {{ total }}</span>
        <UButton size="sm" variant="ghost" :disabled="busy || index >= total - 1" :aria-label="t('console.nextRecord')" @click="emit('next')">{{ t('console.nextRecord') }}<ChevronRight :size="14" /></UButton>
      </div>
    </template>

    <div class="rd2" :aria-busy="busy">
      <div class="rd2__head">
        <slot name="summary" />
        <div v-if="$slots.tabs" class="rd2__tabs"><slot name="tabs" /></div>
        <!-- 翻条失败保留原阅读位置，重试入口仍须可见。 -->
        <slot name="navigationError" />
      </div>
      <div class="rd2__main"><slot name="main" /></div>
    </div>

    <template v-if="$slots.footer" #footer><slot name="footer" /></template>
  </UDialog>
</template>

<style scoped>
.rd__nav { display: flex; align-items: center; gap: 2px; }
.rd__pos { min-width: 52px; text-align: center; font-size: var(--text-sm); }
.rd2 { display: grid; gap: var(--space-4); }
/* 吸顶：抵消对话框正文的上内边距，滚动时摘要条与标签栏始终可见 */
.rd2__head { position: sticky; top: calc(var(--space-4) * -1); z-index: var(--z-sticky); display: grid; gap: var(--space-3); margin-top: calc(var(--space-4) * -1); padding-top: var(--space-4); background: var(--surface); }
.rd2__head:empty { display: none; }
.rd2__tabs { border-bottom: 1px solid var(--line); }
.rd2__main { display: grid; gap: var(--space-5); align-content: start; min-width: 0; min-height: 360px; }
</style>
