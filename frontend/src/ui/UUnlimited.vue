<script setup lang="ts">
import { Infinity as InfinityIcon } from '@lucide/vue'
import { t } from '@/i18n'

/** 列表中「不限」的图形表达：灰色 ∞，悬停提示文字；表单输入使用文字占位。 */
withDefaults(defineProps<{ size?: number }>(), { size: 16 })
</script>

<template>
  <span class="u-unl" :title="t('common.values.unlimited')" role="img" :aria-label="t('common.values.unlimited')"><InfinityIcon :size="size" /></span>
</template>

<style scoped>
.u-unl { display: inline-flex; align-items: center; color: var(--text-3); vertical-align: middle; }
</style>
