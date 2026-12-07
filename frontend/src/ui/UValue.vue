<script setup lang="ts">
import { computed } from 'vue'
import USkeleton from './USkeleton.vue'
import { t } from '@/i18n'

/**
 * 四态数值：加载中 / 未知 / 0 / 有值。
 * null 或 undefined 表示"未采集或未知"，显示 —，与真实的 0 严格区分。
 */
const props = defineProps<{
  value?: number | string | null
  loading?: boolean
  format?: (v: number) => string
  unknownHint?: string
}>()

const text = computed(() => {
  if (props.value == null)
    return null
  return typeof props.value === 'number' && props.format ? props.format(props.value) : String(props.value)
})
</script>

<template>
  <USkeleton v-if="loading" width="3.2em" />
  <span v-else-if="text == null" class="u-unknown" :title="unknownHint ?? t('console.unknown')">—</span>
  <span v-else class="num">{{ text }}</span>
</template>

<style scoped>
.u-unknown { color: var(--text-3); cursor: pointer; }
</style>
