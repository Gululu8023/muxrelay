<script setup lang="ts">
import { CircleAlert, CircleCheck, LoaderCircle } from '@lucide/vue'
import { computed } from 'vue'
import { UButton, UDialog, UProgress } from '@/ui'
import type { OutboundProxyRecord } from '@/api/modules/proxies'
import { t } from '@/i18n'

export interface TestRow { proxy: OutboundProxyRecord, state: 'pending' | 'running' | 'ok' | 'failed' | 'skipped' | 'unknown', ms: number | null, reason?: string }
const props = defineProps<{ open: boolean, rows: TestRow[] }>()
const emit = defineEmits<{ close: [] }>()
// 只按已收到的逐项结果计数，接口返回前不虚构服务端执行进度。
const done = computed(() => props.rows.filter(row => !['pending', 'running'].includes(row.state)).length)
const running = computed(() => done.value < props.rows.length)
const summary = computed(() => Object.fromEntries(['ok', 'failed', 'unknown', 'skipped'].map(state => [state, props.rows.filter(row => row.state === state).length])))
const label = (row: TestRow) => t(row.state === 'ok' ? 'console.success' : row.state === 'unknown' ? 'console.unknown' : 'console.' + row.state)
</script>
<template>
  <UDialog :open="open" :title="t('console.proxy.results')" :description="running ? t('console.account.import.progress', { complete: done, total: rows.length }) : t('console.proxy.resultsSummary', summary)" size="md" @close="emit('close')">
    <UProgress :value="rows.length ? done / rows.length * 100 : 0" />
    <ul class="tr">
      <li v-for="row in rows" :key="row.proxy.id">
        <LoaderCircle v-if="row.state === 'running'" :size="15" class="is-spin" />
        <CircleCheck v-else-if="row.state === 'ok'" :size="15" class="is-ok" />
        <CircleAlert v-else-if="row.state === 'failed' || row.state === 'unknown'" :size="15" class="is-bad" />
        <span v-else class="tr__dot" />
        <b>{{ row.proxy.name }}</b><span class="mono faint">{{ row.proxy.endpoint }}</span>
        <span class="tr__r" :class="{ 'is-bad': row.state === 'failed' }"><template v-if="row.state === 'ok'">{{ row.ms }}ms</template><template v-else>{{ row.reason || label(row) }}</template></span>
      </li>
    </ul>
    <template #footer><UButton variant="primary" :disabled="running" @click="emit('close')">{{ t('console.proxy.finish') }}</UButton></template>
  </UDialog>
</template>
<style scoped>
.tr { margin: var(--space-3) 0 0; padding: 0; list-style: none; }
.tr li { display: grid; grid-template-columns: 18px auto 1fr auto; align-items: center; gap: var(--space-3); padding: 8px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.tr__r { color: var(--text-2); }
.tr__dot { width: 8px; height: 8px; border-radius: 50%; background: var(--line-strong); margin: 0 4px; }
.is-ok { color: var(--ok); } .is-bad { color: var(--danger); }
.is-spin { animation: spin 0.9s linear infinite; color: var(--info); }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
