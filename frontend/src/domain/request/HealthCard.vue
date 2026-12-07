<script setup lang="ts">
import { t } from '@/i18n'
import { computed } from 'vue'
import { UCard,UEmpty,USkeleton } from '@/ui'
import type { UsageOverviewHealth } from '@/api/modules/usage'
import ChartSummary from '@/patterns/ChartSummary.vue'
import type { SummaryItem } from '@/patterns/ChartSummary.vue'
import { fmtCompact, fmtPercent } from '@/utils/format'
export interface HourPick { hour:number|null,cls:'all'|'2xx'|'4xx'|'5xx' }
const props=defineProps<{data?:UsageOverviewHealth,loading?:boolean,selected?:HourPick|null}>()
const emit=defineEmits<{pick:[selection:HourPick]}>()
const s=computed(()=>{const points=props.data?.points??[],ok=points.map(point=>point.featureCounts.httpSuccess??0),e4=points.map(point=>point.featureCounts.clientError??0),e5=points.map(point=>point.featureCounts.serverError??0);return{labels:points.map(point=>point.label),ok,e4,e5,total:points.map((_,i)=>ok[i]!+e4[i]!+e5[i]!)}})
const empty=computed(()=>props.data?.totalRequests === 0),max=computed(()=>Math.max(1,...s.value.total))
const labelEvery = computed(() => Math.max(1, Math.ceil(s.value.labels.length / 6)))
const statusMissing = computed(() => !!props.data && props.data.points.some(point => (point.featureCounts.statusKnown ?? 0) < point.totalRequests))
const dim=(index:number)=>!!props.selected&&props.selected.hour!=null&&props.selected.hour!==index
const isSel=(index:number,cls:HourPick['cls'])=>props.selected?.hour===index&&props.selected.cls===cls
const summary = computed<SummaryItem[]>(() => [
  ...(['2xx', '4xx', '5xx'] as const).map((cls, i) => ({ key: cls, label: cls, color: ['var(--ok-solid)', 'var(--warn-solid)', 'var(--danger-solid)'][i], value: props.data ? fmtCompact(props.data.featureCounts[['httpSuccess','clientError','serverError'][i]!] ?? 0) : null, clickable: !!props.data, active: props.selected?.hour === null && props.selected.cls === cls })),
  { key: 'rate', label: t('common.v47d2ca1352'), value: props.data?.successRate == null ? null : fmtPercent(props.data.successRate * 100) },
])
function pickSummary(key: string) { if (key !== 'rate') emit('pick', { hour: null, cls: key as HourPick['cls'] }) }
</script>
<template>
  <UCard :title="t('console.requests.health')" :description="t(statusMissing ? 'console.requests.healthPartial' : 'console.requests.statusTimelineHint')">
    <ChartSummary :items="summary" @pick="pickSummary" />
    <USkeleton v-if="loading" width="100%" height="200px" />
    <UEmpty v-else-if="empty" :title="t('console.requests.empty')" :hint="t('console.requests.v1c4539f99b')" />
    <UEmpty v-else-if="!data" :title="t('console.unknown')" :hint="t('console.requests.healthUnknown')" />
    <template v-else>
      <div class="hc__bars" role="img" :aria-label="t('console.requests.v77f27a4fdc')">
        <div
          v-for="(l, i) in s.labels" :key="data.points[i]!.bucket" class="hc__col" :class="{ 'is-dim': dim(i) }" :title="t('console.requests.statusTimelineBar', { label: l, ok: s.ok[i]!, client: s.e4[i]!, server: s.e5[i]! })"
          tabindex="0" @click="emit('pick', { hour: i, cls: 'all' })" @keydown.enter="emit('pick', { hour: i, cls: 'all' })"
        >
          <div class="hc__stack" :style="{ height: `${(s.total[i]! / max) * 100}%` }">
            <i :class="{ 'is-sel': isSel(i, '5xx') }" style="background: var(--danger-solid)" :style="{ flex: s.e5[i] }" @click.stop="emit('pick', { hour: i, cls: '5xx' })" />
            <i :class="{ 'is-sel': isSel(i, '4xx') }" style="background: var(--warn-solid)" :style="{ flex: s.e4[i] }" @click.stop="emit('pick', { hour: i, cls: '4xx' })" />
            <i :class="{ 'is-sel': isSel(i, '2xx') }" style="background: var(--ok-solid)" :style="{ flex: s.ok[i] }" @click.stop="emit('pick', { hour: i, cls: '2xx' })" />
          </div>
        </div>
      </div>
      <div class="hc__x"><span v-for="(l, i) in s.labels" :key="data.points[i]!.bucket" class="mono">{{ i % labelEvery === 0 ? l : '' }}</span></div>
    </template>
  </UCard>
</template>
<style scoped>
:deep(.u-card__body) { display: flex; flex-direction: column; }
.hc__bars { display: flex; align-items: flex-end; gap: 3px; flex: 1; height: 200px; min-height: 200px; border-bottom: 1px solid var(--line); }
.hc__col { flex: 1; height: 100%; display: flex; align-items: flex-end; cursor: pointer; transition: opacity var(--dur) var(--ease); }
.hc__col.is-dim { opacity: 0.4; }
/* 悬停：整根柱子上浮并提亮；选中的段保持提亮 */
.hc__stack { width: 100%; display: flex; flex-direction: column; border-radius: 2px 2px 0 0; overflow: hidden; transition: transform var(--dur-fast) var(--ease), filter var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease); }
.hc__col:hover .hc__stack, .hc__col:focus-visible .hc__stack { transform: translateY(-4px); box-shadow: var(--shadow-2); }
.hc__col:hover { opacity: 1; }
.hc__stack > i { transition: filter var(--dur-fast) var(--ease); }
.hc__stack > i:hover { filter: brightness(1.1); }
.hc__stack > i.is-sel { filter: brightness(1.15); }
.hc__x { display: flex; gap: 3px; margin-top: 4px; font-size: 11px; color: var(--text-3); }
.hc__x span { flex: 1; min-width: 0; overflow: visible; white-space: nowrap; }
</style>
