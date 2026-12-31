import request from '../../request'
import type { RequestOptions } from '../../request'
import type { RequestLocation, RequestLocationDetection } from '../../types/location'
import type { ProviderRequestProfiles } from './profiles'

export type AccountAffinity = 'relaxed' | 'preferred' | 'strict'

export type RotationStrategy = 'smart' | 'quota_reset_priority' | 'round_robin' | 'sticky'

export interface ResetWindowWeights {
  fiveHour: number
  weekly: number
  monthly: number
}

export interface SmartSchedulingConfig {
  loadWeight: number
  quotaWeight: number
  healthWeight: number
  latencyWeight: number
  resetWeight: number
  queueWeight: number
  resetWindowWeights: ResetWindowWeights
}

export interface RuntimeSettings {
  configRevision: number
  smartScheduling: SmartSchedulingConfig
  smartSchedulingDefaults: SmartSchedulingConfig
  quotaResetWindowWeights: ResetWindowWeights
  quotaResetWindowWeightsDefaults: ResetWindowWeights
  providerRequestProfiles: ProviderRequestProfiles

  requestLocationEnabled: boolean
  requestLocation: RequestLocation
  modelMappings: Record<string, string>
  anthropicModelMappings: Record<string, string>
  refreshMarginSeconds: number
  refreshConcurrency: number
  maxConcurrentPerAccount: number
  openaiGuardianReservedConcurrency: number
  openaiAccountAffinity: AccountAffinity
  anthropicAccountAffinity: AccountAffinity
  maxAccountRotations: number
  openaiSessionAffinityTtlHours: number
  anthropicSessionAffinityTtlHours: number
  maxWaitingPerKey: number
  maxWaitingPerAccount: number
  keyQueueTimeoutSeconds: number
  accountQueueTimeoutSeconds: number
  switchAccountOnQueueFailure: boolean
  maxRetryAfterSeconds: number
  qualityCheckFirstResponseTimeoutSeconds: number
  qualityCheckIdleTimeoutSeconds: number
  responsesMaxDecompressedBodyBytes: number
  rotationStrategy: RotationStrategy
  minCodexDesktopVersion: string | null
  minCodexCliVersion: string | null
  minClaudeCodeVersion: string | null
  usageRetentionDays: number
  opsEventRetentionDays: number
  auditRetentionDays: number
  accountWarmupEnabled: boolean
  accountWarmupCron: string
  accountWarmupModel: string | null
  anthropicAccountWarmupEnabled: boolean
  anthropicAccountWarmupCron: string
  anthropicAccountWarmupModel: string | null
  resetCreditOnLowWeeklyQuota: boolean
  resetCreditLeadMinutes: number
  resetCreditMaxWeeklyRemainingPercent: number | null
  updatedAt: string
  updatedAtDisplay: string
}

export type UpdateSettings = Omit<RuntimeSettings, 'updatedAt' | 'updatedAtDisplay' | 'smartSchedulingDefaults' | 'quotaResetWindowWeightsDefaults'>
export function getSettings(options: RequestOptions = {}) { return request<RuntimeSettings>({ url: '/api/admin/settings', method: 'GET', ...options }) }
export function updateSettings(data: UpdateSettings, options: RequestOptions = {}) { return request<RuntimeSettings>({ url: '/api/admin/settings/update', method: 'POST', data, ...options }) }
export function detectRequestLocation(options: RequestOptions = {}) { return request<RequestLocationDetection>({ url: '/api/admin/settings/location/detect', method: 'POST', timeout: 25000, ...options }) }
