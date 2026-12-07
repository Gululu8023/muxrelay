import type { RequestOptions } from '../request'
import request from '../request'

export interface BackupSettingsView {
  settingsRevision: number
  storageRevision: number
  endpoint: string | null
  region: string | null
  bucket: string | null
  accessKeyId: string | null
  hasSecretAccessKey: boolean
  prefix: string | null
  forcePathStyle: boolean
  verified: boolean
  scheduleEnabled: boolean
  cronExpression: string | null
  retentionDays: number
  retentionCount: number
  nextRunAt: string | null
  nextRunAtDisplay: string | null
  lastVerifiedAt: string | null
  lastVerifiedAtDisplay: string | null
  updatedAt: string
  updatedAtDisplay: string
}

export interface UpdateBackupStoragePayload {
  expectedRevision: number
  endpoint: string
  region: string
  bucket: string
  accessKeyId: string
  secretAccessKey?: string
  prefix: string
  forcePathStyle: boolean
}

export interface UpdateBackupSchedulePayload {
  expectedRevision: number
  scheduleEnabled: boolean
  cronExpression: string
  retentionDays: number
  retentionCount: number
}

export interface ConnectionTestResult {
  ok: boolean
  stage: string
  code: string | null
  message: string
}

export type BackupTriggerKind = 'manual' | 'scheduled'
export type BackupStatus
  = | 'queued'
    | 'dumping'
    | 'uploading'
    | 'completed'
    | 'failed'
    | 'deleting'

/** 与数据库归档并列的附属对象 */
export interface BackupObject {
  objectKey: string
  sizeBytes: number
  sha256: string
}

/** 可下载的归档：数据库或 Claude 隐私存储（veil 映射卷） */
export type BackupArtifact = 'database' | 'privacyStore'

export interface BackupRecord {
  id: string
  triggerKind: BackupTriggerKind
  status: BackupStatus
  scheduledAt: string | null
  scheduledAtDisplay: string | null
  objectKey: string
  sizeBytes: number | null
  sha256: string | null
  /** Claude 隐私存储快照；映射卷从未初始化时为空 */
  privacyStore: BackupObject | null
  attemptCount: number
  errorCode: string | null
  errorMessage: string | null
  startedAt: string | null
  startedAtDisplay: string | null
  completedAt: string | null
  completedAtDisplay: string | null
  expiresAt: string | null
  expiresAtDisplay: string | null
  createdAt: string
  createdAtDisplay: string
  updatedAt: string
  updatedAtDisplay: string
}

export interface BackupRecordPage {
  items: BackupRecord[]
  page: {
    page: number
    pageSize: number
    total: number
    totalPages: number
  }
}

export interface BackupRecordsParams {
  page: number
  pageSize: number
  status?: BackupStatus
  trigger?: BackupTriggerKind
}

export interface DownloadUrlResult {
  url: string
  fileName: string
  expiresInSeconds: number
}

interface BackupIdParam {
  backupId: string
}

export function getBackupSettings(options: RequestOptions = {}) {
  return request<BackupSettingsView>({
    url: '/api/admin/settings/backups',
    method: 'GET',
    ...options,
  })
}

export function updateBackupStorage(data: UpdateBackupStoragePayload, options: RequestOptions = {}) {
  return request<BackupSettingsView>({
    url: '/api/admin/settings/backups/storage/update',
    method: 'POST',
    data,
    ...options,
  })
}

export function testBackupStorage(options: RequestOptions = {}) {
  return request<ConnectionTestResult>({
    url: '/api/admin/settings/backups/storage/test',
    method: 'POST',
    ...options,
  })
}

export function updateBackupSchedule(data: UpdateBackupSchedulePayload, options: RequestOptions = {}) {
  return request<BackupSettingsView>({
    url: '/api/admin/settings/backups/schedule/update',
    method: 'POST',
    data,
    ...options,
  })
}

export function getBackupRecords(data: BackupRecordsParams, options: RequestOptions = {}) {
  return request<BackupRecordPage>({
    url: '/api/admin/settings/backups/records',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getBackupRecord(backupId: string, options: RequestOptions = {}) {
  return request<BackupRecord>({ url: '/api/admin/settings/backups/record', params: { backupId }, ...options })
}

export function getBackupTasks(options: RequestOptions = {}) {
  return request<{ items: BackupRecord[] }>({ url: '/api/admin/settings/backups/tasks', ...options })
}

export function createBackup(data: { expiresInDays: number }, options: RequestOptions = {}) {
  return request<BackupRecord>({
    url: '/api/admin/settings/backups/create',
    method: 'POST',
    data,
    ...options,
  })
}

interface BackupDownloadParam extends BackupIdParam {
  artifact?: BackupArtifact
}

export function getBackupDownloadUrl(data: BackupDownloadParam, options: RequestOptions = {}) {
  return request<DownloadUrlResult>({
    url: '/api/admin/settings/backups/download-url',
    method: 'POST',
    data,
    ...options,
  })
}

export function deleteBackup(data: BackupIdParam, options: RequestOptions = {}) {
  return request<BackupRecord>({
    url: '/api/admin/settings/backups/delete',
    method: 'POST',
    data,
    ...options,
  })
}
