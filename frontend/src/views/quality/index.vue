<script setup lang="ts">
import { ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Fingerprint, History } from '@lucide/vue'
import type { Run } from '@/api/modules/quality'
import { t } from '@/i18n'
import PageHeader from '@/layout/PageHeader.vue'
import { UButton } from '@/ui'
import Bank from './Bank.vue'
import { isActive } from './present'
import Records from './Records.vue'
import Result from './Result.vue'
import Setup from './Setup.vue'
import { useBench, type Provider } from './useBench'

/** 左侧选择检测条件和账号，右侧开始检测，并在同一位置显示题目和结果。 */
const route = useRoute(), router = useRouter()
const bench = useBench(), bank = ref(false), records = ref(false), focused = ref<Run>()
function openRecords(run?: Run) { focused.value = run; records.value = true }
/** 主页面只展示同条件的最新一次。目录或记录尚未就绪、已有更新的批次时，按原编号查看。 */
async function focus(run: Run) {
  if (!isActive(run)) { openRecords(run); return }
  const adopted = await bench.adopt(run)
  if (adopted === undefined) return
  if (!adopted || !bench.settled || bench.last?.id !== run.id) openRecords(run)
}
async function reuse(run: Run, stillViewing: () => boolean) { if (await bench.adopt(run, stillViewing)) records.value = false }
async function recover() {
  const query = route.query
  const task = await bench.recover()
  if (task && route.query === query && !query.account && !query.task && !records.value && !bank.value) openRecords(task.runs[0])
}
if (bench.pending) void recover()

// 任务列表带入检测批次，账号管理带入账号。处理后清除参数，刷新页面不会再次跳转。
async function follow() {
  const query = route.query, { task, run, account, provider } = query
  if (!task && !account) { void bench.begin(); return }
  if (typeof task === 'string') {
    const found = await bench.linkedTask(task, typeof run === 'string' ? run : undefined)
    if (found && route.query === query) await focus(found)
  } else if (account) await bench.select((provider === 'anthropic' ? 'anthropic' : 'openai') as Provider, [account].flat().filter((id): id is string => !!id))
  if (route.name === 'quality' && route.query === query) void router.replace({ name: 'quality' })
}
watch(() => route.query, () => { if (route.name === 'quality') void follow() }, { immediate: true })
</script>

<template>
  <div class="page-fill">
    <PageHeader :title="t('quality.title')" :description="t('quality.description')"><template #actions>
      <div class="qw__actions"><UButton @click="openRecords()"><template #icon><History :size="15" /></template>{{ t('quality.records') }}</UButton><UButton @click="bank = true"><template #icon><Fingerprint :size="15" /></template>{{ t('quality.bank') }}</UButton></div>
    </template></PageHeader>
    <div class="qw"><Setup :bench="bench" @records="openRecords" /><Result :bench="bench" @recover="recover" @focus="focus" /></div>
  </div>
  <Records :open="records" :focus="focused" @close="records = false" @reuse="reuse" />
  <Bank v-if="bank" @close="bank = false" @changed="bench.refreshCatalogs()" />
</template>

<style scoped>
.qw__actions { display: flex; gap: 8px; }
/* 两张卡片始终等高，视口过矮时由页面滚动，不压缩卡片内容 */
.qw { flex: 1 0 auto; display: grid; grid-template: minmax(0, 1fr) / 360px minmax(0, 1fr); gap: var(--space-4); height: 0; min-height: 800px; }
@media (max-width: 860px) { .qw { flex: none; grid-template: none / minmax(0, 1fr); height: auto; min-height: 0; } }
</style>
