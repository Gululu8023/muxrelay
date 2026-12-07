<script setup lang="ts">
import { Moon, Sun } from '@lucide/vue'
import { computed, nextTick } from 'vue'
import { UIconButton } from '@/ui'
import { useTheme } from '@/theme/useTheme'
import { t } from '@/i18n'
const { config } = useTheme()
const next = computed(() => config.mode === 'dark' ? 'light' : 'dark')
const label = computed(() => t('common.appearance.toggleLabel', { current: t('common.appearance.' + config.mode), next: t('common.appearance.' + next.value) }))
// 整页交叉淡化（View Transitions，时长见 base.css）；不支持或用户要求减少动态时直接切换。
function toggle() {
  const target = next.value
  const swap = async () => { config.mode = target; await nextTick() }
  if (!('startViewTransition' in document) || matchMedia('(prefers-reduced-motion: reduce)').matches) void swap()
  else document.startViewTransition(swap)
}
</script>
<template>
  <!-- 图标表示点击后切换到的模式：深色下显示太阳，浅色下显示月亮 -->
  <UIconButton :label="label" @click="toggle">
    <Sun v-if="config.mode === 'dark'" :size="16" /><Moon v-else :size="16" />
  </UIconButton>
</template>
