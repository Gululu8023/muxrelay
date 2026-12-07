<script setup lang="ts">
import { Eye, EyeOff, KeyRound } from '@lucide/vue'
import { computed, ref } from 'vue'
import { UButton, UField, UInput, UNotice } from '@/ui'
import { BRAND } from '@/brand/brand'
import BrandLogo from '@/brand/BrandLogo.vue'
import ThemeToggle from '@/layout/ThemeToggle.vue'
import LocaleSwitch from '@/layout/LocaleSwitch.vue'
import LoginBackdrop from '@/views/login/LoginBackdrop.vue'
import { useAuthStore } from '@/stores/modules/auth'
import { useLoginFeedback } from '@/composables/useLoginFeedback'
import { t } from '@/i18n'

const auth = useAuthStore(), key = ref(''), show = ref(false)
const { error, limited, waitLabel, title, hint, clear, failure } = useLoginFeedback('key')
const loading = computed(() => auth.loading)
const blocker = computed(() => loading.value ? '' : limited.value ? waitLabel.value : key.value.trim() ? '' : t('entry.enterKey'))
async function submit() {
  if (loading.value || blocker.value) return
  clear()
  try {
    // 原始 Key 只存在于提交表单；后续读取用 HttpOnly 会话，不能写入浏览器存储。
    const session = await auth.login({ mode: 'key', apiKey: key.value.trim() })
    if (session) key.value = ''
  } catch (cause) { failure(cause) }
}
</script>

<template>
  <div class="kg">
    <LoginBackdrop />
    <div class="kg__tools"><LocaleSwitch /><ThemeToggle /></div>
    <form id="client-key-login" name="client-key-login" class="auth-card kg__card" autocomplete="off" novalidate @submit.prevent="submit">
      <div class="kg__brand"><BrandLogo :size="32" /><b>{{ BRAND.name }}</b></div>
      <header>
        <h1>{{ t('entry.keyTitle') }}</h1>
        <p>{{ t('entry.keyHint') }}</p>
      </header>
      <UField :label="t('console.auth.key')">
        <UInput v-model="key" name="client-key-value" :type="show ? 'text' : 'password'" mono :disabled="loading" autocomplete="new-password" :aria-label="t('console.auth.key')" :placeholder="t('console.auth.keyPlaceholder')">
          <template #icon><KeyRound :size="15" /></template>
          <template #suffix><button type="button" class="auth-card__eye" :aria-label="t(show ? 'console.auth.hide' : 'console.auth.show')" @click.prevent="show = !show"><EyeOff v-if="show" :size="15" /><Eye v-else :size="15" /></button></template>
        </UInput>
      </UField>
      <UNotice v-if="error" :tone="error === 'down' ? 'warn' : 'danger'" :title="title">{{ hint }}</UNotice>
      <UButton type="submit" variant="primary" class="auth-card__submit" :loading="loading" :disabled="loading || !!blocker">{{ loading ? t('entry.verifying') : blocker || t('entry.viewUsage') }}</UButton>
      <footer class="kg__foot">{{ t('entry.sessionHint') }}</footer>
    </form>
  </div>
</template>

<style scoped>
.kg { position: relative; isolation: isolate; min-height: 100%; display: grid; place-items: center; padding: 48px var(--space-5); }
.kg__tools { display: flex; align-items: center; gap: var(--space-2); position: absolute; top: var(--space-5); right: var(--space-5); z-index: 1; }
/* 卡片表面见 auth-card.css */
.kg__card { position: relative; z-index: 1; width: min(440px, 100%); }
.kg__brand { display: flex; align-items: center; gap: 10px; }
.kg__brand b { font-size: 17px; font-weight: 650; }
.kg__card h1 { margin: 0; font-size: var(--text-page); font-weight: 700; }
.kg__card header p { margin: 6px 0 0; font-size: var(--text-md); line-height: 1.6; color: var(--text-2); }
.kg__foot { font-size: var(--text-xs); color: var(--text-2); }
</style>
<style scoped src="@/views/login/auth-card.css"></style>
