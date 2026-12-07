<script setup lang="ts">
import { RouterView, useRoute } from 'vue-router'
import { UConfirmHost, UToastHost, UButton, UNotice } from '@/ui'
import AppShell from '@/layout/AppShell.vue'
import { useAuthStore } from '@/stores/modules/auth'
import { t } from '@/i18n'
import { router } from '@/router'

/** 管理端与 Key 持有者端是两种身份、两套外壳：后者不加载管理端导航。 */
const route = useRoute()
const auth = useAuthStore()
function retry() {
  void router.replace(window.location.pathname + window.location.search).catch(() => {})
}
</script>

<template>
  <div v-if="!auth.sessionChecked" class="session-status">
    <UNotice v-if="auth.sessionError" tone="danger">{{ t('console.auth.restoreFailed') }}</UNotice>
    <UButton :loading="auth.checking" @click="retry">{{ t(auth.checking ? 'console.loading' : 'console.retry') }}</UButton>
  </div>
  <RouterView v-else-if="route.meta.standalone" :key="auth.sessionGeneration" />
  <AppShell v-else-if="auth.isAdmin" :key="auth.sessionGeneration" />
  <UToastHost />
  <UConfirmHost />
</template>
<style scoped>
.session-status { min-height: 100%; display: grid; align-content: center; justify-items: center; gap: var(--space-3); }
</style>
