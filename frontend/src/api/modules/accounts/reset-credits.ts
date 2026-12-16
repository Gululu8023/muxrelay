import type { RequestOptions } from '../../request'
import type { AccountIdParam } from './types'
import request from '../../request'

export interface AccountResetCredit {
  id: string
  status: string | null
  title: string | null
  expiresAt: string | null
  expiresAtDisplay: string | null
  resetType: string | null
  remaining: number | null
  usableNow: boolean | null
  canConsume: boolean
  clears: string[]
}

export interface AccountResetCreditsResponse {
  availableCount: number
  credits: AccountResetCredit[]
  pendingRedemption: { requestId: string, creditId: string, outcome: string | null } | null
}

export interface AccountResetCreditResultResponse {
  code: string
  credit: AccountResetCredit | null
}

export interface AccountResetCreditAutomation {
  enabled: boolean
  weeklyTriggerRemainingPercent: number | null
  leadMinutes: number
  nextDiscoveryAt: string | null
  nextConsumeAt: string | null
  lastResult: string | null
}

interface AccountResetCreditConsumeParam extends AccountIdParam {
  creditId?: string
  redeemRequestId: string
}

interface AccountResetCreditAutomationParam extends AccountIdParam {
  enabled: boolean
}

export function getAccountResetCredits(data: AccountIdParam, options: RequestOptions = {}) {
  return request<AccountResetCreditsResponse>({
    url: '/api/admin/accounts/reset-credits',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getPendingAccountResetCredit(data: AccountIdParam, options: RequestOptions = {}) {
  return request<Pick<AccountResetCreditsResponse, 'pendingRedemption'>>({
    url: '/api/admin/accounts/reset-credits/pending',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function consumeAccountResetCredit(data: AccountResetCreditConsumeParam, options: RequestOptions = {}) {
  return request<AccountResetCreditResultResponse>({
    url: '/api/admin/accounts/reset-credits',
    method: 'POST',
    data,
    ...options,
  })
}

export function resolveAccountResetCredit(data: { accountId: string, redeemRequestId: string, confirm: 'verified_upstream' }, options: RequestOptions = {}) {
  return request<void>({ url: '/api/admin/accounts/reset-credits/resolve', method: 'POST', data, ...options })
}

export function getAccountResetCreditAutomation(data: AccountIdParam, options: RequestOptions = {}) {
  return request<AccountResetCreditAutomation>({
    url: '/api/admin/accounts/reset-credits/automation',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function setAccountResetCreditAutomation(data: AccountResetCreditAutomationParam, options: RequestOptions = {}) {
  return request<AccountResetCreditAutomation>({
    url: '/api/admin/accounts/reset-credits/automation',
    method: 'POST',
    data,
    ...options,
  })
}
