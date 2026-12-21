<script setup lang="ts">
import { computed } from 'vue'
import type { UsageAdmissionContext } from '@/api/modules/usage'
import { formatDate, formatUsd, t } from '@/i18n'

const props = defineProps<{ admission: UsageAdmissionContext | null | undefined }>()
// 只显示请求当时保存的窗口，缺失的历史限额不能用当前设置补齐。
const windows = computed(() => {
  const budget = props.admission?.budget
  if (!budget) return []
  return (['daily', 'weekly', 'thirtyDay', 'lifetime'] as const).flatMap(period => {
    const window = budget[period]
    return window ? [[period, window] as const] : []
  })
})
</script>

<template>
  <div v-if="admission?.budget" class="rb">
    <p class="faint">{{ t('console.requests.history.budgetHint') }}</p>
    <div class="rb__row"><span>{{ t('console.requests.history.observedAt') }}</span><span class="mono">{{ formatDate(admission.observedAt) }}</span></div>
    <section v-for="[period, window] in windows" :key="period" class="rb__window">
      <b>{{ t('console.requests.history.' + period) }}</b>
      <div class="rb__row"><span>{{ t('console.requests.history.usedUsd') }}</span><span class="mono" :title="window.usedUsd == null ? t('console.requests.history.notRecorded') : undefined">{{ window.usedUsd == null ? '—' : formatUsd(window.usedUsd, 'exact') }}</span></div>
      <div class="rb__row"><span>{{ t('console.requests.history.limitUsd') }}</span><span class="mono">{{ window.limitUsd === '0' ? t('console.unlimited') : formatUsd(window.limitUsd, 'exact') }}</span></div>
      <div class="rb__row"><span>{{ t('console.requests.history.windowStart') }}</span><span class="mono">{{ window.windowStart == null ? '—' : formatDate(window.windowStart) }}</span></div>
      <div class="rb__row"><span>{{ t('console.requests.history.windowEnd') }}</span><span class="mono">{{ period === 'lifetime' ? t('console.key.neverResets') : window.windowEnd == null ? '—' : formatDate(window.windowEnd) }}</span></div>
    </section>
  </div>
  <p v-else class="faint">{{ t('console.requests.history.notRecorded') }}</p>
</template>

<style scoped>
.rb { display: grid; gap: var(--space-2); }
.rb p { margin: 0; line-height: 1.5; }
.rb__window { display: grid; gap: var(--space-2); padding-top: var(--space-2); border-top: 1px solid var(--line); }
.rb__row { display: flex; justify-content: space-between; gap: 12px; }
.rb__row > :last-child { text-align: right; overflow-wrap: anywhere; }
</style>
