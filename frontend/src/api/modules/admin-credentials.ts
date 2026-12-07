import request from '../request'

export function getAdminApiKeyStatus() {
  return request<{ exists: boolean }>({ url: '/api/admin/settings/admin-api-key', method: 'GET', silent: true })
}
export function regenerateAdminApiKey() {
  return request<{ key: string }>({ url: '/api/admin/settings/admin-api-key/regenerate', method: 'POST', silent: true })
}
export function deleteAdminApiKey() {
  return request<{ message: string }>({ url: '/api/admin/settings/admin-api-key/delete', method: 'POST', silent: true })
}
