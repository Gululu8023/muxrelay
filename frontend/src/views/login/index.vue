<script setup lang="ts">
import { Eye, EyeOff, Gauge, KeyRound, ShieldCheck, Shuffle, User } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { UButton, UField, UIconTile, UInput, UNotice } from '@/ui'
import { BRAND } from '@/brand/brand'
import BrandLogo from '@/brand/BrandLogo.vue'
import ThemeToggle from '@/layout/ThemeToggle.vue'
import LocaleSwitch from '@/layout/LocaleSwitch.vue'
import LoginBackdrop from './LoginBackdrop.vue'
import LoginScene from './LoginScene.vue'
import { useAuthStore } from '@/stores/modules/auth'
import { useLoginFeedback } from '@/composables/useLoginFeedback'
import { t } from '@/i18n'

const router = useRouter(), auth = useAuthStore()
const card = ref<HTMLElement | null>(null)
const STAGES = computed(() => [
  { label: t('entry.scheduling'), icon: Shuffle, hue: 'blue' as const },
  { label: t('entry.quota'), icon: Gauge, hue: 'orange' as const },
  { label: t('entry.review'), icon: ShieldCheck, hue: 'purple' as const },
  { label: t('entry.privacy'), icon: EyeOff, hue: 'cyan' as const },
])
const account = ref('muxadmin'), secret = ref(''), show = ref(false)
const { error, limited, waitLabel, title, hint, clear, failure } = useLoginFeedback('admin')
const loading = computed(() => auth.loading)
const blocker = computed(() => loading.value ? '' : limited.value ? waitLabel.value : !account.value.trim() ? t('entry.enterAccount') : !secret.value ? t('entry.enterPassword') : '')
const canSubmit = computed(() => !loading.value && !blocker.value)
async function submit() {
  if (!canSubmit.value) return
  clear()
  try {
    const session = await auth.login({ mode: 'admin', username: account.value.trim(), password: secret.value })
    if (!session) return
    secret.value = ''
    await router.replace('/')
  } catch (cause) { failure(cause) }
}
</script>

<template>
  <div class="lg">
    <LoginBackdrop />
    <LoginScene :anchor="card" />
    <div class="lg__tools"><LocaleSwitch /><ThemeToggle /></div>

    <div class="lg__inner">
      <section class="lg__intro" aria-hidden="true">
        <div class="lg__brand"><BrandLogo :size="36" /><b>{{ BRAND.name }}</b></div>
        <h1>{{ t('entry.headline') }}</h1>
        <p>{{ t('entry.intro') }}</p>
        <ul class="lg__stages">
          <li v-for="s in STAGES" :key="s.label"><UIconTile :icon="s.icon" :hue="s.hue" size="sm" />{{ s.label }}</li>
        </ul>
      </section>

      <form id="admin-login" name="admin-login" ref="card" class="auth-card lg__card" autocomplete="on" novalidate @submit.prevent="submit">
        <div class="lg__brand lg__brand--narrow"><BrandLogo :size="32" /><b>{{ BRAND.name }}</b></div>
        <header>
          <h2>{{ t('entry.adminTitle') }}</h2>
          <p>{{ t('entry.adminHint') }}</p>
        </header>

        <div class="lg__fields">
          <UField :label="t('console.auth.username')">
            <UInput id="admin-login-username" v-model="account" name="username" :disabled="loading" autocomplete="username" :aria-label="t('console.auth.username')" :placeholder="t('entry.accountPlaceholder')">
              <template #icon><User :size="15" /></template>
            </UInput>
          </UField>
          <UField :label="t('console.auth.password')">
            <UInput id="admin-login-password" v-model="secret" name="password" :type="show ? 'text' : 'password'" :disabled="loading" autocomplete="current-password" :aria-label="t('console.auth.password')" :placeholder="t('entry.passwordPlaceholder')">
              <template #icon><KeyRound :size="15" /></template>
              <template #suffix><button type="button" class="auth-card__eye" :aria-label="t(show ? 'console.auth.hide' : 'console.auth.show')" @click.prevent="show = !show"><EyeOff v-if="show" :size="15" /><Eye v-else :size="15" /></button></template>
            </UInput>
          </UField>
        </div>

        <UNotice v-if="error" :tone="error === 'down' ? 'warn' : 'danger'" :title="title">{{ hint }}</UNotice>

        <UButton type="submit" variant="primary" class="auth-card__submit" :loading="loading" :disabled="!canSubmit">{{ loading ? t('console.auth.signingIn') : blocker || t('console.auth.signIn') }}</UButton>

        <footer class="lg__foot mono">{{ BRAND.version }}</footer>
      </form>
    </div>
  </div>
</template>

<style scoped>
.lg { position: relative; isolation: isolate; min-height: 100%; display: grid; place-items: center; padding: 48px var(--space-5); }
.lg__tools { display: flex; align-items: center; gap: var(--space-2); position: absolute; top: var(--space-5); right: var(--space-5); z-index: 1; }
.lg__inner { position: relative; z-index: 1; width: min(1240px, 100%); display: grid; grid-template-columns: minmax(0, 1fr) 420px; align-items: center; gap: 72px; }

.lg__intro { display: grid; gap: var(--space-4); justify-items: start; align-self: start; margin-top: 4vh; }
.lg__brand { display: flex; align-items: center; gap: 10px; }
.lg__brand b { font-size: 18px; font-weight: 650; }
.lg__intro h1 { margin: var(--space-4) 0 0; font-size: 34px; line-height: 1.25; font-weight: 700; letter-spacing: -0.3px; }
.lg__intro p { margin: 0; max-width: 640px; font-size: var(--text-lg); line-height: 1.6; color: var(--text-2); }
.lg__stages { display: flex; gap: var(--space-2); margin: var(--space-3) 0 0; padding: 0; list-style: none; }
.lg__stages li { display: flex; align-items: center; gap: 8px; padding: 6px 12px 6px 6px; border-radius: var(--radius-md); background: color-mix(in srgb, var(--surface) 55%, transparent); border: 1px solid color-mix(in srgb, var(--accent) 14%, var(--line)); font-size: var(--text-sm); font-weight: 600; }

/* 卡片表面见 auth-card.css；这里只管位置。卡片是路由场景里的网关节点，层级在场景之上 */
.lg__card { position: relative; z-index: 1; }
.lg__card header h2 { margin: 0; font-size: var(--text-page); font-weight: 700; }
.lg__card header p { margin: 6px 0 0; font-size: var(--text-md); color: var(--text-2); }
.lg__brand--narrow { display: none; }
.lg__fields { display: grid; gap: var(--space-4); }
.lg__foot { font-size: var(--text-xs); color: var(--text-3); }

@media (max-width: 1100px) {
  .lg__inner { grid-template-columns: minmax(0, 420px); justify-content: center; }
  .lg__intro { display: none; }
  .lg__brand--narrow { display: flex; }
}
</style>
<style scoped src="./auth-card.css"></style>
