<script setup lang="ts">
import StatusText from '@/domain/shared/StatusText.vue'
import { Copy, KeyRound, LockKeyhole, LogOut, Trash2, UserRound } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { UButton, UDialog, UField, UIconButton, UInput, UMenu, UNotice } from '@/ui'
import type { MenuItem } from '@/ui'
import { useToast } from '@/composables/useToast'
import { changeAdminPassword } from '@/api/modules/login'
import { getAdminApiKeyStatus, regenerateAdminApiKey, deleteAdminApiKey } from '@/api/modules/admin-credentials'
import { useAuthStore } from '@/stores/modules/auth'
import { operationError } from '@/utils/errors'
import { copyToClipboard } from '@/utils/clipboard'
import { t } from '@/i18n'

defineProps<{ collapsed: boolean }>()
const router = useRouter()
const auth = useAuthStore()
const toast = useToast()
const dialog = ref<'password' | 'apikey' | 'logout' | null>(null)
const busy = ref(false)
const error = ref('')
const keyAction = ref<'regenerate' | 'delete' | null>(null)
const current = ref('')
const next = ref('')
const confirm = ref('')
const hasKey = ref<boolean | null>(null)
const fresh = ref<string | null>(null)
const items = computed<MenuItem[]>(() => [
  { key: 'password', label: t('console.auth.changePassword'), icon: LockKeyhole },
  { key: 'apikey', label: t('console.auth.apiKey'), icon: KeyRound },
  { key: 'logout', label: t('console.auth.logout'), icon: LogOut, danger: true, divider: true },
])
function clearSecrets() {
  current.value = ''; next.value = ''; confirm.value = ''; fresh.value = null
}
function close() {
  if (busy.value) return
  clearSecrets()
  dialog.value = null
  keyAction.value = null
}
async function submitPassword() {
  if (busy.value) return
  if (next.value.length < 12) { error.value = t('console.auth.passwordShort'); return }
  if (next.value === current.value) { error.value = t('console.auth.passwordSame'); return }
  if (next.value !== confirm.value) { error.value = t('console.auth.passwordMismatch'); return }
  busy.value = true
  error.value = ''
  try {
    await changeAdminPassword({ currentPassword: current.value, newPassword: next.value })
    // 密码事务成功即撤销全部旧会话；不能再调用依赖旧身份的接口。
    clearSecrets()
    auth.invalidateSession()
    auth.broadcastChange()
    toast.push(t('console.auth.passwordSaved'), 'success')
    await router.replace('/login')
  }
  catch (cause) { error.value = operationError(cause) }
  finally { busy.value = false }
}
async function mutateKey(action: 'regenerate' | 'delete') {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    if (action === 'regenerate') {
      const result = await regenerateAdminApiKey()
      fresh.value = result.key
      hasKey.value = true
    }
    else {
      await deleteAdminApiKey()
      fresh.value = null
      hasKey.value = false
      toast.push(t('console.deleted'), 'success')
    }
    keyAction.value = null
  }
  catch (cause) { error.value = operationError(cause) }
  finally { busy.value = false }
}
async function copyKey() {
  if (!fresh.value) return
  if (await copyToClipboard(fresh.value)) toast.push(t('common.feedback.copied'), 'success')
  else error.value = t('common.errors.copy')
}
async function signOut() {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    // 仅在服务端确认撤销后离开，失败继续保留当前身份。
    if (await auth.logout()) await router.replace('/login')
  }
  catch (cause) { error.value = operationError(cause) }
  finally { busy.value = false }
}
async function loadKey() {
  busy.value = true
  error.value = ''
  try { hasKey.value = (await getAdminApiKeyStatus()).exists }
  catch (cause) { error.value = operationError(cause) }
  finally { busy.value = false }
}
function onSelect(key: string) {
  clearSecrets()
  error.value = ''
  keyAction.value = null
  dialog.value = key as typeof dialog.value
  if (key === 'apikey') {
    hasKey.value = null
    void loadKey()
  }
}
</script>
<template>
  <UMenu :items="items" align="start" @select="onSelect">
    <template #trigger="{ toggle, open }"><UIconButton :label="t('console.auth.account')" :pressed="open" @click="toggle"><UserRound :size="16" /></UIconButton></template>
  </UMenu>
  <UDialog :open="dialog === 'password'" :title="t('console.auth.changePassword')" size="sm" @close="close">
    <div class="am__form">
      <UField :label="t('console.auth.currentPassword')"><UInput v-model="current" type="password" autocomplete="current-password" :disabled="busy" :aria-label="t('console.auth.currentPassword')" /></UField>
      <UField :label="t('console.auth.newPassword')" :hint="t('console.auth.passwordHint')"><UInput v-model="next" type="password" autocomplete="new-password" :disabled="busy" :aria-label="t('console.auth.newPassword')" /></UField>
      <UField :label="t('console.auth.confirmPassword')" :error="error"><UInput v-model="confirm" type="password" autocomplete="new-password" :disabled="busy" :aria-label="t('console.auth.confirmPassword')" /></UField>
    </div>
    <UNotice tone="warn" class="am__notice">{{ t('console.auth.passwordWarning') }}</UNotice>
    <UNotice v-if="error" tone="danger" class="am__notice">{{ error }}</UNotice>
    <template #footer><UButton :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton><UButton variant="primary" :loading="busy" @click="submitPassword">{{ t('console.auth.saveAndSignIn') }}</UButton></template>
  </UDialog>
  <UDialog :open="dialog === 'apikey'" :title="t('console.auth.apiKey')" :description="t('console.auth.apiKeyHint')" size="md" @close="close">
    <div class="am__form"><UField :label="t('console.auth.keyStatus')" :hint="t('console.auth.keyWarning')"><StatusText :tone="hasKey ? 'ok' : 'neutral'">{{ t(hasKey === null ? 'console.unknown' : hasKey ? 'console.enabled' : 'console.auth.keyMissing') }}</StatusText></UField></div>
    <template v-if="fresh">
      <UNotice tone="warn" class="am__notice">{{ t('console.auth.keyOnce') }}</UNotice>
      <div class="am__box mono">{{ fresh }}</div>
      <UButton @click="copyKey"><template #icon><Copy :size="14" /></template>{{ t('console.auth.copy') }}</UButton>
    </template>
    <UNotice v-if="error" tone="danger" class="am__notice">{{ error }}</UNotice>
    <UNotice v-if="keyAction" tone="warn" class="am__notice">{{ t('console.auth.keyConfirm') }}</UNotice>
    <template #footer>
      <UButton v-if="hasKey === null" :loading="busy" @click="loadKey">{{ t('console.retry') }}</UButton>
      <template v-else-if="keyAction"><UButton :disabled="busy" @click="keyAction = null">{{ t('console.cancel') }}</UButton><UButton variant="danger" :loading="busy" @click="mutateKey(keyAction!)">{{ t('console.confirm') }}</UButton></template>
      <template v-else><UButton variant="danger" :disabled="!hasKey || busy" @click="keyAction = 'delete'"><template #icon><Trash2 :size="14" /></template>{{ t('console.delete') }}</UButton><UButton variant="primary" :loading="busy" @click="hasKey ? keyAction = 'regenerate' : mutateKey('regenerate')">{{ t(hasKey ? 'console.auth.regenerate' : 'console.auth.generate') }}</UButton></template>
    </template>
  </UDialog>
  <UDialog :open="dialog === 'logout'" :title="t('console.auth.logout')" size="sm" @close="close">
    <p class="muted">{{ t('console.auth.logoutConfirm') }}</p>
    <UNotice v-if="error" tone="danger" class="am__notice">{{ error }}</UNotice>
    <template #footer><UButton :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton><UButton variant="primary" :loading="busy" @click="signOut">{{ t('console.auth.logout') }}</UButton></template>
  </UDialog>
</template>
<style scoped>
.am__notice { margin-top: var(--space-3); }
.am__form { display: grid; gap: var(--space-4); }
.am__box { margin: var(--space-3) 0; padding: var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); word-break: break-all; user-select: all; }
</style>
