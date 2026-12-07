<script setup lang="ts">
import { computed } from 'vue'
import { UBadge } from '@/ui'
import type { Tone } from '@/ui'

/** HTTP 状态码标签：2xx 成功，429 警告，其余错误。 */
const props = defineProps<{ status: number }>()
const tone = computed<Tone>(() => (props.status < 300 ? 'ok' : props.status === 429 ? 'warn' : 'danger'))
</script>

<template>
  <UBadge :tone="tone"><span class="mono">{{ status }}</span></UBadge>
</template>
