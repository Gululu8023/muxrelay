<script setup lang="ts">
import { computed } from 'vue'
import type { AccountStatus } from '@/api/modules/accounts'
import type { Tone } from '@/ui'
import { UPopover } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import { t, formatDate } from '@/i18n'
const props = defineProps<{ status: AccountStatus, reason?: string | null, errorCode?: string | null, recoverAt?: string | null }>()
const tones: Record<AccountStatus, Tone> = { normal: 'ok', quota_paused: 'warn', quota_exhausted: 'warn', rate_limited: 'info', disabled: 'neutral', error: 'danger' }
const help = computed(() => props.status !== 'normal' && props.status !== 'disabled')
const recover = computed(() => {
  if (!props.recoverAt) return null
  const minutes = Math.max(0, Math.ceil((Date.parse(props.recoverAt) - Date.now()) / 60000))
  return minutes < 60 ? t('console.account.recoverMinutes', { count: minutes }) : minutes < 1440 ? t('console.account.recoverHours', { count: Math.round(minutes / 60) }) : t('console.account.recoverDays', { count: Math.round(minutes / 1440) })
})
const advice = computed(() => props.status === 'error' ? [t('console.account.reauth'), t('console.account.vf1768cbcb9'), t('console.account.va27666978f')] : props.status === 'rate_limited' ? [t('console.account.v71327be17c'), t('console.account.v0b0f6b2172')] : [t('console.account.vc49b42a371'), t('console.account.v2057c6d467')])
</script>
<template>
  <UPopover v-if="help"><template #trigger><StatusText :tone="tones[status]">{{ t('console.account.status.' + status) }}<span v-if="recover" class="sb__eta">· {{ recover }}</span></StatusText></template><div class="sb"><b>{{ t('console.account.status.' + status) }}</b><p>{{ t('console.account.statusHint.' + status) }}<template v-if="recoverAt"> · {{ t('console.account.recovery') }} {{ formatDate(recoverAt) }}</template></p><div v-if="reason || errorCode" class="sb__reason"><span>{{ t('console.account.v0c9b4215ad') }}</span><code v-if="errorCode">{{ errorCode }}</code>{{ reason }}</div><div class="sb__advice"><span>{{ t('console.account.vabee497473') }}</span><ul><li v-for="item in advice" :key="item">{{ item }}</li></ul></div></div></UPopover>
  <StatusText v-else :tone="tones[status]">{{ t('console.account.status.' + status) }}</StatusText>
</template>
<style scoped>
.sb__eta { margin-left: 4px; font-weight: 500; opacity: 0.85; }
.sb { display: grid; gap: 8px; min-width: 220px; }
.sb p { color: var(--text-2); }
.sb span { display: block; margin-bottom: 2px; font-size: var(--text-xs); color: var(--text-3); }
.sb__reason { padding: 8px; border-radius: var(--radius-sm); background: var(--danger-soft); word-break: break-word; }
.sb ul { margin: 0; padding-left: 1.1em; display: grid; gap: 2px; }
</style>