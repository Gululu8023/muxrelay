<script setup lang="ts">
import { KeyRound, ShieldCheck } from '@lucide/vue'

/**
 * 认证方式图标：盾牌 = OAuth（蓝），钥匙 = API Key（紫）；悬停给文字。
 * 用色相区分两种类型（不是状态）。彩色图形已经足够醒目，不垫底色块，只占位对齐。
 */
defineProps<{ method: 'oauth' | 'apikey', size?: number }>()
</script>

<template>
  <span class="ai" :title="method === 'oauth' ? 'OAuth' : 'API Key'" :class="method === 'oauth' ? 'tint-blue' : 'tint-purple'" :style="{ width: `${size ?? 22}px`, height: `${size ?? 22}px` }">
    <ShieldCheck v-if="method === 'oauth'" :size="(size ?? 22) * 0.64" :stroke-width="2.2" />
    <KeyRound v-else :size="(size ?? 22) * 0.64" :stroke-width="2.2" />
  </span>
</template>

<style scoped>
.ai { display: inline-grid; place-items: center; flex: none; color: var(--tint-text); }
</style>
