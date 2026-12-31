<script setup lang="ts">
import { ChevronRight } from '@lucide/vue'
import { computed } from 'vue'
import { UCard, UEmpty, UPopover, USkeleton, USparkline } from '@/ui'
import type { UsageErrorReason, UsageOverviewHealth } from '@/api/modules/usage'
import { formatNumber, t } from '@/i18n'
import { percent, requestFailureRate } from './requestColumns'
// 原因、计数和趋势来自服务端同一快照，不对分页记录做局部聚合。
const props = defineProps<{ groups?: UsageErrorReason[], health?: UsageOverviewHealth, loading?: boolean, title?: string, description?: string, selected?: string | null }>()
const errorRate = computed(() => percent(requestFailureRate(props.health)))
const emit = defineEmits<{ pick: [reason: UsageErrorReason] }>()
const identity = (g: UsageErrorReason) => g.source + ':' + g.code
const tone = (s: string) => s === 'upstream' ? 'danger' : 'warn'
</script>
<template>
  <UCard :title="title ?? t('console.requests.errorReasons')" :description="description ?? t('console.requests.errorReasonHint')">
    <template #actions><UPopover v-if="health"><template #trigger><button type="button" class="er__sum" :aria-label="t('console.requests.failureRate')">{{ t('console.requests.errorSummary', { failed: health.failedRequests, incomplete: health.incompleteRequests }) }} · {{ t('console.requests.failureRate') }} {{ errorRate }}</button></template>{{ t('console.requests.failureRateHint') }}</UPopover></template>
    <USkeleton v-if="loading" width="100%" height="200px" />
    <UEmpty v-else-if="!groups" :title="t('console.unknown')" />
    <UEmpty v-else-if="!groups?.length" :title="t('console.requests.noErrors')" :hint="t('console.requests.noErrorsHint')" />
    <ul v-else class="er"><li v-for="g in groups" :key="identity(g)">
      <button type="button" class="er__row" :class="{ 'is-sel': selected === identity(g), 'is-dim': selected && selected !== identity(g) }" @click="emit('pick', g)">
        <span class="er__src" :class="'is-' + tone(g.source)">{{ t('console.requests.origins.' + g.source) }}</span>
        <span class="er__code mono" :title="g.code">{{ g.code }}</span><b class="er__n mono">{{ formatNumber(g.count) }}</b>
        <span class="er__spark"><USparkline :points="g.trend" :color="tone(g.source) === 'danger' ? 'var(--danger-solid)' : 'var(--warn-solid)'" /></span>
        <span class="er__scope">{{ t('console.requests.scopeCounts.' + (g.accounts ? 'accounts' : 'keys'), { count: g.accounts || g.keys }) }}</span><ChevronRight :size="14" class="er__go" />
      </button>
    </li></ul>
  </UCard>
</template>
<style scoped>
.er__sum { padding: 0; border: 0; background: none; font: inherit; cursor: pointer; font-size: var(--text-sm); color: var(--text-2); }
.er__sum b { color: var(--danger); font-weight: 650; }
.er__sum b.is-warn { color: var(--warn); }
.er { margin: 0; padding: 0; list-style: none; display: grid; }
.er li + li { border-top: 1px solid var(--line); }
.er__row { display: grid; grid-template-columns: 64px minmax(120px, 1fr) 28px 64px minmax(0, 96px) 14px; align-items: center; gap: var(--space-3); width: 100%; min-height: 44px; padding: 0 var(--space-1); border: 0; border-radius: var(--radius-sm); background: none; color: var(--text); font: inherit; font-size: var(--text-sm); text-align: left; cursor: pointer; }
.er__row:hover, .er__row.is-sel { background: var(--surface-hover); }
.er__row.is-dim { opacity: 0.5; }
.er__src { justify-self: start; white-space: nowrap; padding: 1px 8px; border-radius: var(--radius-pill); font-size: var(--text-xs); font-weight: 600; }
.er__src.is-danger { background: var(--danger-soft); color: var(--danger); }
.er__src.is-warn { background: var(--warn-soft); color: var(--warn); }
.er__src.is-neutral { background: var(--surface-2); color: var(--text-2); }
.er__code { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
.er__n { text-align: right; font-weight: 650; }
.er__spark { height: 22px; }
.er__scope { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); }
.er__go { color: var(--text-3); }
</style>
