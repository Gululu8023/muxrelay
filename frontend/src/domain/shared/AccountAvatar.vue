<script setup lang="ts">
import { KeyRound, ShieldCheck } from '@lucide/vue'
const providerLabel = (provider: string) => ({ openai: 'OpenAI', anthropic: 'Anthropic' })[provider as 'openai' | 'anthropic'] ?? provider
import ProviderMark from './ProviderMark.vue'

/**
 * 账号头像：平台图标方块 + 右下角认证方式小角标（盾牌 = OAuth，钥匙 = API Key）。
 * 取代字母头像与单独的「平台」列：平台和认证方式是账号的固有属性，跟名称放在一起最好认。
 */
defineProps<{ provider: string, auth: string }>()
</script>

<template>
  <span class="aa" :title="`${providerLabel(provider)} · ${auth === 'oauth' ? 'OAuth' : 'API Key'}`">
    <ProviderMark :provider="provider" :label="false" :size="30" />
    <span class="aa__badge" :class="auth === 'oauth' ? 'tint-blue' : 'tint-purple'" aria-hidden="true">
      <ShieldCheck v-if="auth === 'oauth'" :size="10" :stroke-width="2.4" />
      <KeyRound v-else :size="10" :stroke-width="2.4" />
    </span>
  </span>
</template>

<style scoped>
.aa { position: relative; display: inline-flex; flex: none; }
.aa__badge {
  position: absolute; right: -4px; bottom: -4px; display: grid; place-items: center; width: 16px; height: 16px;
  border-radius: 50%; background: color-mix(in srgb, var(--tint-solid) 16%, var(--surface)); color: var(--tint-text); box-shadow: 0 0 0 1.5px var(--surface), 0 0 0 2.5px var(--line);
}
</style>
