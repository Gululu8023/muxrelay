<script setup lang="ts">
import { onScopeDispose, ref, watch } from 'vue'
import { UButton, UDialog } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import { probeProxy } from '@/api/modules/proxies'
import type { OutboundProxyTest } from '@/api/modules/proxies'
import { locationText } from './locationText'
import { operationError } from '@/utils/errors'
import { formatNumber, i18n, t } from '@/i18n'

/**
 * 服务器自身出口测试：不创建代理、不改账号绑定。
 * 账号未绑定代理时一律直连（不继承环境代理），所以「直连」才是这些账号的真实出口；
 * 「部署环境代理」只影响后台请求，未配置环境变量时结果与直连相同。
 */
const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ close: [] }>()
type Route = 'direct' | 'deployment'
type Outcome = { loading: boolean, result?: OutboundProxyTest, error?: string }
const outcomes = ref<Record<Route, Outcome>>({ direct: { loading: false }, deployment: { loading: false } })
let controller = new AbortController()

function run() {
  controller.abort(); controller = new AbortController()
  const signal = controller.signal
  for (const route of ['direct', 'deployment'] as const) {
    outcomes.value[route] = { loading: true }
    probeProxy({ proxyUrl: '', useDeploymentProxy: route === 'deployment', detectLocation: true }, { signal, silent: true })
      .then(result => { if (!signal.aborted) outcomes.value[route] = { loading: false, result } })
      .catch(cause => { if (!signal.aborted) outcomes.value[route] = { loading: false, error: operationError(cause) } })
  }
}
watch(() => props.open, open => { if (open) run(); else controller.abort() })
onScopeDispose(() => controller.abort())

function location(result: OutboundProxyTest) {
  const detection = result.location
  if (detection.status === 'detected') return locationText(detection.location, detection.localizedNames[i18n.global.locale.value])
  if (detection.status === 'failed') return detection.message
  return detection.status === 'conflict' ? t('console.proxy.egressConflict') : '—'
}
const ips = (result: OutboundProxyTest) => [result.exitIpv4, result.exitIpv6].filter(Boolean).join(' / ') || result.exitIp || '—'
</script>

<template>
  <UDialog :open="open" :title="t('console.proxy.egressTitle')" :description="t('console.proxy.egressHint')" size="md" @close="emit('close')">
    <section v-for="route in (['direct', 'deployment'] as const)" :key="route" class="ep">
      <header class="ep__head">
        <b>{{ t(route === 'direct' ? 'console.proxy.egressDirect' : 'console.proxy.egressDeployment') }}</b>
        <StatusText v-if="outcomes[route].loading" tone="info">{{ t('console.loading') }}</StatusText>
        <StatusText v-else-if="outcomes[route].error || (outcomes[route].result && !outcomes[route].result!.success)" tone="danger">{{ t('console.proxy.testFailed') }}</StatusText>
        <StatusText v-else-if="outcomes[route].result" tone="ok">{{ t('console.proxy.testOk') }}</StatusText>
      </header>
      <p class="ep__hint">{{ t(route === 'direct' ? 'console.proxy.egressDirectHint' : 'console.proxy.egressDeploymentHint') }}</p>
      <p v-if="outcomes[route].error" class="ep__err">{{ outcomes[route].error }}</p>
      <dl v-else-if="outcomes[route].result" class="ep__facts">
        <div><dt>{{ t('console.proxy.exitIp') }}</dt><dd class="mono">{{ ips(outcomes[route].result!) }}</dd></div>
        <div><dt>{{ t('console.proxy.location') }}</dt><dd>{{ location(outcomes[route].result!) }}</dd></div>
        <div><dt>{{ t('console.dashboard.tabs.latency') }}</dt><dd class="mono">{{ formatNumber(outcomes[route].result!.latencyMs) }} ms</dd></div>
        <div v-if="!outcomes[route].result!.success" class="is-wide"><dt>{{ t('console.proxy.results') }}</dt><dd>{{ outcomes[route].result!.message }}</dd></div>
      </dl>
    </section>
    <template #footer>
      <UButton :disabled="outcomes.direct.loading || outcomes.deployment.loading" @click="run">{{ t('console.retry') }}</UButton>
      <UButton @click="emit('close')">{{ t('console.close') }}</UButton>
    </template>
  </UDialog>
</template>

<style scoped>
.ep { display: grid; gap: var(--space-2); padding: var(--space-3) 0; }
.ep + .ep { border-top: 1px solid var(--line); }
.ep:first-of-type { padding-top: 0; }
.ep__head { display: flex; align-items: center; gap: var(--space-3); }
.ep__hint { margin: 0; font-size: var(--text-sm); color: var(--text-3); line-height: 1.5; }
.ep__err { margin: 0; font-size: var(--text-sm); color: var(--danger); }
.ep__facts { margin: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--space-3); padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); }
.ep__facts div { display: grid; gap: 2px; min-width: 0; }
.ep__facts .is-wide { grid-column: 1 / -1; }
.ep__facts dt { font-size: var(--text-xs); color: var(--text-3); }
.ep__facts dd { margin: 0; font-size: var(--text-sm); overflow-wrap: anywhere; }
</style>
