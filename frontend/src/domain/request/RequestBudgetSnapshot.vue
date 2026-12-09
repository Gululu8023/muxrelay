<script setup lang="ts">
import type { UsageAdmissionContext } from '@/api/modules/usage'
import { formatDate, formatUsd, t } from '@/i18n'

defineProps<{ admission: UsageAdmissionContext | null | undefined }>()
const windows = ['daily', 'weekly'] as const
</script>

<template>
  <div v-if="admission?.budget" class="rb">
    <p class="faint">{{ t('console.requests.history.budgetHint') }}</p>
    <div class="rb__row"><span>{{ t('console.requests.history.observedAt') }}</span><span class="mono">{{ formatDate(admission.observedAt) }}</span></div>
    <section v-for="window in windows" :key="window" class="rb__window">
      <b>{{ t('console.requests.history.' + window) }}</b>
      <div class="rb__row"><span>{{ t('console.requests.history.usedUsd') }}</span><span class="mono" :title="admission.budget[window].usedUsd == null ? t('console.requests.history.notRecorded') : undefined">{{ admission.budget[window].usedUsd == null ? '—' : formatUsd(admission.budget[window].usedUsd, 'exact') }}</span></div>
      <div class="rb__row"><span>{{ t('console.requests.history.limitUsd') }}</span><span class="mono">{{ admission.budget[window].limitUsd === '0' ? t('console.unlimited') : formatUsd(admission.budget[window].limitUsd, 'exact') }}</span></div>
      <div class="rb__row"><span>{{ t('console.requests.history.windowStart') }}</span><span class="mono">{{ admission.budget[window].windowStart == null ? '—' : formatDate(admission.budget[window].windowStart) }}</span></div>
      <div class="rb__row"><span>{{ t('console.requests.history.windowEnd') }}</span><span class="mono">{{ admission.budget[window].windowEnd == null ? '—' : formatDate(admission.budget[window].windowEnd) }}</span></div>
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
