import type { RequestOptions } from '../request'
import type { RequestLocation, RequestLocationDetection } from '../types/location'
import request from '../request'

export interface DetectedProxyLocation {
  location: RequestLocation
  localizedNames: Record<string, { region: string, city: string }>
  exitIpv4: string | null
  exitIpv6: string | null
  detectedAt: string
}

export interface OutboundProxyTest {
  location: RequestLocationDetection
  success: boolean
  latencyMs: number
  exitIp: string | null
  exitIpv4: string | null
  exitIpv6: string | null
  message: string
}

export interface OutboundProxyRecord {
  maxWebsocketConnections: number
  enabled: boolean
  autoLocation: boolean
  detectedLocation: DetectedProxyLocation | null
  location: RequestLocation | null
  id: string
  name: string
  endpoint: string
  hasAuthentication: boolean
  revision: number
  accountCount: number
  lastTestAt: string | null
  lastTestAtDisplay: string | null
  lastTest: OutboundProxyTest | null
  createdAt: string
  createdAtDisplay: string
  updatedAt: string
  updatedAtDisplay: string
}

interface ProxyPage {
  items: OutboundProxyRecord[]
  page: { page: number, pageSize: number, total: number, totalPages: number }
}

export interface OutboundProxyAccount {
  id: string
  name: string
  email: string | null
  provider: string
  authenticationKind: string
  planType: string | null
  planTypeDisplay: string | null
  groups: { id: string, name: string }[]
  enabled: boolean
}

interface ProxyAccountPage {
  items: OutboundProxyAccount[]
  page: ProxyPage['page']
}

interface PageParams {
  page: number
  pageSize: number
  search?: string
}

interface ProxyListParams extends PageParams {
  enabled?: boolean
  testStatus?: 'succeeded' | 'failed' | 'untested'
}

interface ProxyAccountListParams extends PageParams {
  proxyId: string
}

interface ProxyAccountRemoveParam {
  proxyId: string
  accountId: string
}

interface ProxyCreateParam {
  name: string
  proxyUrl: string
  maxWebsocketConnections?: number
  autoLocation?: boolean
  location?: RequestLocation | null
}

interface ProxyIdParam {
  id: string
  revision: number
}

interface ProxyUpdateParam extends ProxyIdParam {
  keepAuthentication?: boolean
  name: string
  enabled?: boolean
  maxWebsocketConnections?: number
  proxyUrl?: string
  autoLocation?: boolean
  location?: RequestLocation | null
}

interface ProxyTestParam extends ProxyIdParam {
  detectLocation?: boolean
}

interface ProxyProbeParam {
  useDeploymentProxy?: boolean
  proxyUrl: string
  detectLocation?: boolean
}

interface ProxyMutationResponse {
  configRevision: number
}

export function getProxyAccounts(data: ProxyAccountListParams, options: RequestOptions = {}) {
  return request<ProxyAccountPage>({
    url: '/api/admin/proxies/accounts',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function removeProxyAccount(data: ProxyAccountRemoveParam, options: RequestOptions = {}) {
  return request<ProxyMutationResponse>({
    url: '/api/admin/proxies/accounts/remove',
    method: 'POST',
    data,
    ...options,
  })
}

export type ProxyBatchResult<T>
  = | { status: 'succeeded', data: T }
    | { status: 'failed', httpStatus: number, code: number, message: string }
    | { status: 'skipped' }

interface ProxyMutation extends ProxyMutationResponse {
  record: OutboundProxyRecord
}

export function getProxyOptions(data: { page: number, pageSize: number, search?: string, enabled?: boolean }, options: RequestOptions = {}) {
  return request<{ items: Pick<OutboundProxyRecord, 'id' | 'name' | 'enabled'>[], page: ProxyPage['page'] }>({ url: '/api/admin/proxies/options', params: data, ...options })
}

export function getProxies(data: ProxyListParams, options: RequestOptions = {}) {
  return request<ProxyPage>({
    url: '/api/admin/proxies',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getProxy(id: string, options: RequestOptions = {}) {
  return request<OutboundProxyRecord>({ url: '/api/admin/proxies/detail', method: 'GET', params: { id }, ...options })
}

export function createProxy(data: ProxyCreateParam[], options: RequestOptions = {}) {
  return request<ProxyBatchResult<ProxyMutation>[]>({
    url: '/api/admin/proxies/create',
    method: 'POST',
    data,
    timeout: 25000 * Math.max(1, data.length),
    ...options,
  })
}

export function updateProxy(data: ProxyUpdateParam, options: RequestOptions = {}) {
  return request<ProxyMutation>({
    url: '/api/admin/proxies/update',
    method: 'POST',
    data,
    timeout: 25000,
    ...options,
  })
}

export function deleteProxy(data: ProxyIdParam, options: RequestOptions = {}) {
  return request<ProxyMutationResponse>({
    url: '/api/admin/proxies/delete',
    method: 'POST',
    data,
    ...options,
  })
}

export function testProxy(data: ProxyTestParam[], options: RequestOptions = {}) {
  return request<ProxyBatchResult<OutboundProxyRecord>[]>({
    url: '/api/admin/proxies/test',
    method: 'POST',
    data,
    timeout: 25000 * Math.max(1, Math.ceil(data.length / 2)),
    ...options,
  })
}

export function probeProxy(data: ProxyProbeParam, options: RequestOptions = {}) {
  return request<OutboundProxyTest>({
    url: '/api/admin/proxies/probe',
    method: 'POST',
    data,
    timeout: 25000,
    ...options,
  })
}
