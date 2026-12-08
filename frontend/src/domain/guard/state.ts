import { computed, inject, provide, ref } from 'vue'
import type { InjectionKey } from 'vue'
import { getGuardSettings } from '@/api/modules/guard'
import { useScope } from '@/composables/useScope'
import { useRemoteData } from '@/composables/useRemoteData'
import { i18n, t } from '@/i18n'
import type { Tone } from '@/ui'
import type { GuardAction } from '@/api/modules/guard'
const context: InjectionKey<ReturnType<typeof createGuardState>> = Symbol('guard')
export function createGuardState() {
  const { scope } = useScope(), asOf = ref(Date.now())
  const settings = useRemoteData(signal => getGuardSettings({ signal, silent: true }), { cache: 'guard.settings', key: () => 'settings' })
  const query = computed(() => ({ start: new Date(asOf.value - 86400000).toISOString(), end: new Date(asOf.value).toISOString(), protocol: scope.value === 'all' ? undefined : scope.value }))
  function refresh() { asOf.value = Date.now(); settings.refresh() }
  const state = { ...settings, query, asOf, refresh, scope, refreshRange: () => { asOf.value = Date.now() } }; provide(context, state); return state
}
export function useGuardState() { const value = inject(context); if (!value) throw new Error('Guard page provider required'); return value }
export const actionTone: Record<GuardAction | 'missing', Tone> = { disabled: 'neutral', allow: 'ok', warn: 'warn', block: 'danger', coverage_error: 'warn', unavailable: 'danger', cancelled: 'neutral', missing: 'neutral' }
export const actionLabel = (value: string | null | undefined) => t('console.guard.action.' + (value ?? 'missing'))

export function guardResultLabel(value: string) {
  const key = 'console.guard.reviewResults.' + value
  return i18n.global.te(key) ? t(key) : value
}
export function upstreamPolicyLabel(value: string) {
  const key = 'console.guard.upstreamPolicies.' + value
  return i18n.global.te(key) ? t(key) + ' · ' + value : value
}
