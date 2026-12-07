<script setup lang="ts">
import { onScopeDispose, ref, watch } from 'vue'
import { getConfigPublication } from '@/api/modules/settings/system'
import { UButton, UNotice } from '@/ui'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = defineProps<{ revision?: number }>()
const pending = ref(false), error = ref('')
let controller = new AbortController(), timer: ReturnType<typeof setTimeout> | undefined, deadline = 0
async function check() {
  if (!props.revision || document.hidden) return
  const signal = controller.signal
  try {
    const value = await getConfigPublication({ signal, silent: true, retry: false })
    if (signal.aborted) return
    pending.value = value.appliedRevision === null || value.appliedRevision < props.revision
    error.value = ''
    // 只在保存版本尚未应用时短期查询，不启动常驻健康探针。
    if (pending.value && !document.hidden && Date.now() < deadline) timer = setTimeout(check, 2000)
  } catch (cause) { if (!signal.aborted) { pending.value = true; error.value = operationError(cause) } }
}
function refresh() { clearTimeout(timer); controller.abort(); controller = new AbortController(); deadline = Date.now() + 60_000; void check() }
watch(() => props.revision, () => { pending.value = !!props.revision; error.value = ''; refresh() }, { immediate: true })
function visible() { clearTimeout(timer); if (!document.hidden && pending.value) refresh() }
document.addEventListener('visibilitychange', visible)
onScopeDispose(() => { controller.abort(); clearTimeout(timer); document.removeEventListener('visibilitychange', visible) })
</script>
<template><UNotice v-if="pending" tone="warn">{{ t('console.settings.pendingApplication') }} <span v-if="error">{{ error }}</span> <UButton size="sm" @click="refresh">{{ t('console.refresh') }}</UButton></UNotice></template>
