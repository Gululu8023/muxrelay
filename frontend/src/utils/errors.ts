import { ApiError } from '@/api/request'
import { t } from '@/i18n'

export function operationError(error: unknown): string {
  if (!(error instanceof ApiError)) return t('common.errors.operation')
  if (error.kind === 'cancelled') return ''
  if (error.status === 409) return t('console.conflict')
  return error.message
}
