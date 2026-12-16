import type { Account } from '@/api/modules/accounts'

/** 未命名账号用完整邮箱或内部 ID 标识，仅用于展示，不回填名称草稿。 */
export function accountLabel(account: Pick<Account, 'name' | 'email' | 'id'> | null) {
  return account ? account.name.trim() || account.email?.trim() || account.id : ''
}
