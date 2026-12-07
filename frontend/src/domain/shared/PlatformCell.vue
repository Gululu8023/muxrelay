<script setup lang="ts">
import { computed } from 'vue'
type Provider = 'openai' | 'anthropic'
import AuthMethodIcon from './AuthMethodIcon.vue'
import ProviderMark from './ProviderMark.vue'

/** 平台列：平台品牌图标 + 认证方式图标并排，两者关联紧密、一起显示一起隐藏；悬停显示「OpenAI · OAuth」。auth 缺省时只显示平台。 */
const props = defineProps<{ provider: Provider, auth?: 'oauth' | 'apikey' }>()
const title = computed(() => [props.provider === 'openai' ? 'OpenAI' : 'Anthropic', props.auth ? (props.auth === 'oauth' ? 'OAuth' : 'API Key') : ''].filter(Boolean).join(' · '))
</script>

<template>
  <span class="pc" :title="title">
    <ProviderMark :provider="provider" :label="false" />
    <AuthMethodIcon v-if="auth" :method="auth" />
  </span>
</template>

<style scoped>
.pc { display: inline-flex; align-items: center; gap: 6px; }
</style>
