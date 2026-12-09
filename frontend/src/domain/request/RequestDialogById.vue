<script setup lang="ts">
import { computed, watch } from 'vue'
import { getUsageRecords } from '@/api/modules/usage'
import { useRemoteData } from '@/composables/useRemoteData'
import { useToast } from '@/composables/useToast'
import RequestDialog from './RequestDialog.vue'
import { provideUsageDetails } from './useUsageDetails'

/**
 * 在其他详情中就地查看单个请求：按请求 ID 精确读取列表行，再复用请求详情弹窗，叠在调用方弹窗之上。
 * 必须显式传 status=all：后端默认只返回成功请求，失败或取消的请求会被误判为不存在。时间窗只用于限定扫描范围，取请求时间前后 1 分钟；记录不存在或已超出保留期时发出 missing，
 * 由调用方在原位置说明，不伪造记录。
 */
const props = defineProps<{ requestId: string | null, at: string | null }>()
const emit = defineEmits<{ close: [], missing: [] }>()
provideUsageDetails()
const toast = useToast()
const { data, loading, error } = useRemoteData(async signal => {
  if (!props.requestId || !props.at) return null
  const at = Date.parse(props.at)
  const page = await getUsageRecords({ requestId: props.requestId, startTime: new Date(at - 60_000).toISOString(), endTime: new Date(at + 60_000).toISOString(), currentPage: 1, pageSize: 1, status: 'all' }, { signal, silent: true })
  return page.items[0] ?? null
}, { key: () => JSON.stringify([props.requestId, props.at]) })
// 列表按请求 ID 精确筛选；地址变化时 useRemoteData 清空旧数据，不会显示上一个请求。
const row = computed(() => props.requestId ? data.value ?? null : null)
// 读取失败不等于记录不存在；退出本次打开状态后，调用方可重新打开并重试。
watch(error, message => { if (props.requestId && message) { toast.push(message, 'danger'); emit('close') } })
watch([loading, data], ([busy, value]) => { if (props.requestId && !busy && value === null) emit('missing') })
</script>
<template>
  <RequestDialog :row="row" :index="0" :total="1" top @close="emit('close')" />
</template>
