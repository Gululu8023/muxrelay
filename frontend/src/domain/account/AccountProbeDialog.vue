<script setup lang="ts">
import { computed, ref, watch, onScopeDispose } from 'vue'
import { CircleCheck, CircleX, LoaderCircle, Wifi } from '@lucide/vue'
import { UButton, UDialog, UInput, UNotice, USelect } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { getAccountModels } from '@/api/modules/accounts'
import { probeAccount } from '@/api/modules/accounts/probe'
import type { ProbeEvent } from '@/api/modules/accounts/probe'
import { useRemoteData } from '@/composables/useRemoteData'
import { useAuthStore } from '@/stores/modules/auth'
import { operationError } from '@/utils/errors'
import { t, formatDate, formatNumber } from '@/i18n'

/**
 * 测试连接弹窗：选模型 → 开始测试 → 查看结果与事件轨迹。account 非空即打开。
 * 测试会向上游发真实生成请求：打开只加载模型列表，必须由用户点「开始测试」才发送；
 * 关闭、切换账号或会话身份变化时取消进行中的流，流结束不等于成功，以 test_complete 事件为准。
 */
const props = defineProps<{ account: Account | null }>()
const emit = defineEmits<{ close: [] }>()
const auth = useAuthStore(), model = ref(''), busy = ref(false), state = ref('idle'), error = ref('')
const events = ref<ProbeEvent[]>([]), output = ref('')
let controller = new AbortController()
function stop() { controller.abort(); busy.value = false; if (state.value === 'running') state.value = 'cancelled' }
function reset() { stop(); state.value = 'idle'; error.value = ''; output.value = ''; events.value = [] }
watch([() => props.account?.id, () => auth.sessionGeneration], () => { reset(); model.value = '' })
onScopeDispose(stop)
function close() { stop(); emit('close') }

const { data: models, error: modelError } = useRemoteData(signal => props.account ? getAccountModels({ accountId: props.account.id }, { signal, silent: true }) : Promise.resolve(null))
watch(models, value => { if (value && !model.value) model.value = value.models[0]?.id ?? '' })

async function run() {
  if (!props.account || !model.value.trim() || busy.value) return
  controller.abort(); controller = new AbortController(); const signal = controller.signal, generation = auth.sessionGeneration
  busy.value = true; state.value = 'running'; error.value = ''; output.value = ''; events.value = []
  try {
    await probeAccount(props.account.id, model.value.trim(), event => {
      if (signal.aborted || generation !== auth.sessionGeneration) return
      if (event.type === 'content') output.value += event.text
      else {
        events.value.push(event)
        if (event.type === 'test_complete') state.value = event.success ? 'success' : 'failed'
        if (event.type === 'error') state.value = 'failed'
      }
    }, signal)
  } catch (cause) {
    if (!signal.aborted && generation === auth.sessionGeneration) { state.value = 'incomplete'; error.value = operationError(cause) }
  } finally { if (!signal.aborted && generation === auth.sessionGeneration) { if (state.value === 'running') state.value = 'incomplete'; busy.value = false } }
}

// 开始取 test_start，完成取终止事件（test_complete / error）；耗时由两者相减，缺任一端则未知。
const startedAt = computed(() => events.value.find(e => e.type === 'test_start')?.occurredAt ?? null)
const finishedAt = computed(() => [...events.value].reverse().find(e => e.type === 'test_complete' || e.type === 'error')?.occurredAt ?? null)
const duration = computed(() => startedAt.value && finishedAt.value ? Date.parse(finishedAt.value) - Date.parse(startedAt.value) : null)
const tone = computed(() => state.value === 'success' ? 'ok' : state.value === 'running' || state.value === 'idle' ? 'neutral' : 'bad')
const subtitle = computed(() => props.account ? [props.account.name, props.account.email || props.account.accountId].filter(Boolean).join(' · ') : '')
</script>

<template>
  <UDialog :open="!!account" :title="t('console.account.probe.title')" :description="subtitle" size="md" @close="close">
    <div class="pb">
      <div class="pb__run">
        <USelect v-if="models?.models.length" v-model="model" :disabled="busy" :options="models.models.map(item => ({ value: item.id, label: item.label || item.id }))" :aria-label="t('console.account.probe.model')" />
        <UInput v-else v-model="model" :disabled="busy" :placeholder="t('console.account.probe.model')" :aria-label="t('console.account.probe.model')" />
        <UButton v-if="busy" @click="stop">{{ t('console.cancel') }}</UButton>
        <UButton v-else variant="primary" :disabled="!model.trim()" @click="run">{{ t(state === 'idle' ? 'console.account.probe.start' : 'console.account.probe.rerun') }}</UButton>
      </div>
      <UNotice tone="info">{{ t('console.account.probe.hint') }}</UNotice>
      <UNotice v-if="error || modelError" tone="danger">{{ error || modelError }}</UNotice>

      <section class="pb__result" :class="`tone-${tone}`">
        <div class="pb__state">
          <LoaderCircle v-if="state === 'running'" :size="18" class="pb__spin" />
          <CircleCheck v-else-if="state === 'success'" :size="18" />
          <Wifi v-else-if="state === 'idle'" :size="18" />
          <CircleX v-else :size="18" />
          <b>{{ t('console.account.probe.state.' + state) }}</b>
        </div>
        <dl class="pb__facts">
          <div><dt>{{ t('console.account.probe.startedAt') }}</dt><dd class="mono">{{ startedAt ? formatDate(startedAt) : '—' }}</dd></div>
          <div><dt>{{ t('console.account.probe.finishedAt') }}</dt><dd class="mono">{{ finishedAt ? formatDate(finishedAt) : '—' }}</dd></div>
          <div><dt>{{ t('console.account.probe.duration') }}</dt><dd class="mono">{{ duration == null ? '—' : formatNumber(duration) + 'ms' }}</dd></div>
        </dl>
        <div v-if="events.length" class="pb__trail">
          <h4>{{ t('console.account.probe.trail') }}</h4>
          <ul class="mono">
            <template v-for="(event, index) in events" :key="index">
              <li v-if="event.type === 'test_start'"><span class="faint mono">{{ formatDate(event.occurredAt) }}</span>{{ event.model }}</li>
              <template v-else-if="event.type === 'stages'"><li v-for="(stage, i) in event.stages" :key="i" :class="stage.succeeded ? 'is-ok' : 'is-bad'"><span class="faint mono">{{ formatDate(event.occurredAt) }}</span>{{ stage.succeeded ? '✓' : '✗' }} {{ stage.stage }} · {{ formatNumber(stage.durationMs) }}ms</li></template>
              <li v-else-if="event.type === 'error'" class="is-bad"><span class="faint mono">{{ formatDate(event.occurredAt) }}</span>{{ [event.source, event.gatewayErrorCode, event.proxyHint, event.sendState, event.upstreamStatus].filter(v => v != null && v !== '').join(' · ') }}</li>
            </template>
          </ul>
        </div>
        <div v-if="output" class="pb__trail">
          <h4>{{ t('console.account.probe.output') }}</h4>
          <pre class="mono">{{ output }}</pre>
        </div>
      </section>
    </div>
    <template #footer><UButton @click="close">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
.pb { display: grid; gap: var(--space-3); }
.pb__run { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: var(--space-2); }
.pb__result { display: grid; gap: var(--space-3); padding: var(--space-4); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface-2); }
.pb__state { display: flex; align-items: center; gap: 8px; font-size: var(--text-md); color: var(--text-2); }
.tone-ok .pb__state { color: var(--ok); }
.tone-bad .pb__state { color: var(--danger); }
.pb__spin { animation: pb-spin 0.8s linear infinite; }
@keyframes pb-spin { to { transform: rotate(360deg); } }
.pb__facts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--space-3); margin: 0; }
.pb__facts dt { font-size: var(--text-xs); color: var(--text-3); }
.pb__facts dd { margin: 2px 0 0; font-size: var(--text-sm); color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pb__trail h4 { margin: 0 0 6px; font-size: var(--fs-section); font-weight: var(--fw-title); color: var(--text-2); }
.pb__trail ul, .pb__trail pre { margin: 0; max-height: 200px; overflow: auto; padding: var(--space-3); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-sm); font-size: var(--text-xs); }
.pb__trail ul { list-style: none; display: grid; gap: 4px; }
.pb__trail li { display: flex; gap: 10px; }
.pb__trail pre { white-space: pre-wrap; }
.pb__trail .is-ok { color: var(--ok); }
.pb__trail .is-bad { color: var(--danger); }
</style>
