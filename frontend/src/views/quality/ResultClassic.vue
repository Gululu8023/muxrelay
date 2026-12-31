<script setup lang="ts">
import { computed } from 'vue'
import { Copy } from '@lucide/vue'
import { t } from '@/i18n'
import { UBadge, UIconButton } from '@/ui'
import { questionTitle, rowsOf, type Sheet } from './present'
import ScoreHead from './ScoreHead.vue'
import { useCopy } from './useCopy'

/** 基准题与变体题成对出现，左右对照才能看出模型是在推理还是套用基准题答案。 */
const props = defineProps<{ sheet: Sheet }>()
const { copyRequest } = useCopy()
const rows = computed(() => rowsOf(props.sheet)), pairs = computed(() => [rows.value.slice(0, 2), rows.value.slice(2, 4)].filter(pair => pair.length))
</script>

<template>
  <div class="rc">
    <ScoreHead :sheet="sheet" :rows="rows" />
    <section v-for="pair in pairs" :key="pair[0]!.index">
      <h3>{{ questionTitle(pair[0]!.question) }}</h3>
      <div>
        <article v-for="(x, i) in pair" :key="x.index">
          <h4>{{ t(i ? 'quality.variant' : 'quality.original') }}<UBadge :tone="x.tone">{{ x.label }}</UBadge><small v-if="x.note">{{ x.note }}</small><UIconButton v-if="x.item" size="sm" :label="t(x.item.request ? 'quality.copyRequest' : 'quality.noRequest')" :disabled="!x.item.request" @click="copyRequest(x)"><Copy :size="14" /></UIconButton></h4>
          <!-- 题目后面附有统一的答题格式要求，这里只显示题目本身 -->
          <p>{{ x.question.prompt.split('\n\n')[0] }}</p>
          <dl class="rc__pair"><div><dt>{{ t('quality.answer') }}</dt><dd :class="'a-' + x.cell">{{ x.answer }}</dd></div><div><dt>{{ t('quality.expected') }}</dt><dd>{{ x.question.expected }}</dd></div></dl>
          <pre :class="{ 'is-empty': !x.item?.answer }">{{ x.reply || x.label }}</pre>
        </article>
      </div>
    </section>
  </div>
</template>

<style scoped>
.rc { container-type: inline-size; display: flex; flex-direction: column; padding: var(--space-4) var(--space-5) var(--space-5); }
dl, dd { margin: 0; } dt { color: var(--text-3); font-size: var(--text-sm); font-weight: 500; }
/* 两组等高，题目最多显示五行，题目和回答过长时在各自区域内滚动 */
section { flex: 1 1 0; min-height: 410px; display: flex; flex-direction: column; margin-top: var(--space-5); } h3 { margin-bottom: 10px; font-size: var(--text-md); font-weight: 650; } .rc section > div { flex: 1; min-height: 0; display: grid; grid-template: auto auto auto minmax(110px, 1fr) / repeat(2, minmax(0, 1fr)); column-gap: var(--space-3); }
/* 左右两张卡片共用行高，题目、答案和回答始终在同一水平线上 */
article { display: grid; grid-row: span 4; grid-template-rows: subgrid; min-width: 0; padding: 14px var(--space-4) var(--space-4); border: 1px solid var(--line); border-radius: var(--radius-md); } h4 { display: flex; align-items: center; gap: 8px; min-height: 28px; font-size: var(--text-md); font-weight: 600; } h4 .u-ib { margin-left: auto; } h4 small { color: var(--warn); font-size: var(--text-sm); font-weight: 500; }
p, pre { margin: 6px 0 14px; font: inherit; line-height: 1.7; white-space: pre-wrap; overflow-wrap: anywhere; } p { max-height: 8.5em; color: var(--text-2); overflow: auto; }
.rc__pair { display: flex; gap: 44px; padding-top: 12px; border-top: 1px solid var(--line); } .rc__pair dd { margin-top: 2px; font-size: var(--text-xl); font-weight: 700; } .a-ok { color: var(--ok); } .a-wrong { color: var(--danger); } .a-void { color: var(--warn); }
pre { min-height: 0; margin: 12px 0 0; padding: 10px 12px; border-radius: var(--radius-sm); background: var(--surface-2); overflow: auto; }
pre.is-empty { display: grid; place-content: center; color: var(--text-3); }
@container (max-width: 640px) { .rc section { flex: none; min-height: 0; } p { max-height: none; } pre { max-height: 260px; } .rc section > div { grid-template: none / minmax(0, 1fr); row-gap: var(--space-3); } article { grid-row: auto; grid-template-rows: none; } }
</style>
