<script setup lang="ts">
import { onScopeDispose, ref, watch } from 'vue'
import { getConfigPublication } from '@/api/modules/settings/system'
import { UButton, UNotice } from '@/ui'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = defineProps<{ revision?: number }>()
const status = ref<'checking' | 'applied' | 'pending' | 'unknown' | 'failed'>('checking'), error = ref('')
let controller = new AbortController(), timer: ReturnType<typeof setTimeout> | undefined, deadline = 0
async function check() {
  if (!props.revision || document.hidden) return
  const signal = controller.signal
  try {
    const value = await getConfigPublication({ signal, silent: true, retry: false })
    if (signal.aborted) return
    status.value = value.appliedRevision === null ? 'unknown' : value.appliedRevision < props.revision ? 'pending' : 'applied'
    error.value = ''
    // 只在保存版本尚未应用时短期查询，不启动常驻健康探针。
    if (['pending', 'unknown'].includes(status.value) && !document.hidden && Date.now() < deadline) timer = setTimeout(check, 2000)
  } catch (cause) { if (!signal.aborted) { status.value = 'failed'; error.value = operationError(cause) } }
}
function refresh() { clearTimeout(timer); controller.abort(); controller = new AbortController(); deadline = Date.now() + 60_000; void check() }
// 尚未查询不代表配置落后；切页时先核对，只有服务端确认后才展示应用状态。
watch(() => props.revision, () => { status.value = 'checking'; error.value = ''; refresh() }, { immediate: true })
function visible() { clearTimeout(timer); if (!document.hidden && status.value !== 'applied') refresh() }
document.addEventListener('visibilitychange', visible)
onScopeDispose(() => { controller.abort(); clearTimeout(timer); document.removeEventListener('visibilitychange', visible) })
</script>
<template><UNotice v-if="revision && ['pending', 'unknown', 'failed'].includes(status)" :tone="status === 'pending' ? 'warn' : 'info'">{{ t('configPublication.' + status) }} <span v-if="error">{{ error }}</span> <UButton size="sm" @click="refresh">{{ t('configPublication.check') }}</UButton></UNotice></template>
