import type { Account, AccountImportSettings } from '@/api/modules/accounts'
import { t } from '@/i18n'
export interface AccountSettingsDraft {
  name: string
  notes: string
  enabled: boolean
  concurrency: string
  weight: string
  access: 'all' | 'allowlist' | 'denylist'
  models: string
  groupIds: string[]
  proxyId: string
}
export function accountDraft(account?: Account): AccountSettingsDraft {
  return { name: account?.name ?? '', notes: account?.notes ?? '', enabled: account?.enabled ?? true,
    concurrency: account?.concurrencyLimit == null ? '' : String(account.concurrencyLimit),
    weight: String(account?.weight ?? 1), access: account?.modelAccess.mode ?? 'all',
    models: account?.modelAccess.models.join(', ') ?? '', groupIds: account?.groups.map(group => group.id) ?? [],
    proxyId: account?.outboundProxyId ?? '' }
}
export function accountSettings(draft: AccountSettingsDraft): AccountImportSettings {
  if ((draft.concurrency && (!/^\d+$/.test(draft.concurrency) || Number(draft.concurrency) < 1 || Number(draft.concurrency) > 4294967295))
    || !/^\d+$/.test(draft.weight) || Number(draft.weight) < 1 || Number(draft.weight) > 100)
    throw new Error(t('console.account.schedulingInvalid'))
  if ([...draft.notes].length > 500) throw new Error(t('console.account.notesInvalid'))
  const models = [...new Set(draft.models.split(/[,\n]/).map(model => model.trim()).filter(Boolean))]
  if (draft.access !== 'all' && !models.length) throw new Error(t('console.account.modelsRequired'))
  return { name: draft.name.trim(), notes: draft.notes.trim(), enabled: draft.enabled,
    concurrencyLimit: draft.concurrency ? Number(draft.concurrency) : null, weight: Number(draft.weight),
    modelAccess: { mode: draft.access, models: draft.access === 'all' ? [] : models }, groupIds: [...draft.groupIds] }
}
