import request from '../request'
import type { RequestOptions } from '../request'
export type PriceBand = 'standard' | 'fast' | 'ultrafast' | 'flex' | 'long_standard' | 'long_fast' | 'long_ultrafast' | 'long_flex' | 'image'
export interface TokenPrices { input: string, output: string, cacheRead: string, cacheWrite: string }
export interface ModelPricing { multiplierBps: number, bands: Partial<Record<PriceBand, TokenPrices>> }
export type PricingMap = Record<string, Record<string, ModelPricing>>
export interface CacheWritePrices { unified: string | null, fiveMinutes: string | null, oneHour: string | null }
export interface PriceRow { id: string, provider: string, model: string, source: 'builtin' | 'synced' | 'manual', standard: TokenPrices | null, sourceStandard: TokenPrices | null, cacheWritePrices: CacheWritePrices | null, multiplierBps: number, image: boolean, deletable: boolean }
export interface PricingQuery { page: number, pageSize: number, provider?: string, search?: string, source?: string }
export interface PricingPage { items: PriceRow[], total: number, page: number, pageSize: number, configRevision: number, syncedAt: string | null, providers: string[] }
export interface PricingDetail { provider: string, model: string, pricing: ModelPricing, sourcePricing: ModelPricing | null, override: ModelPricing | null, deletable: boolean, configRevision: number }
export type PricingChange = { action: 'replace', pricing: ModelPricing } | { action: 'multiplier', multiplierBps: number } | { action: 'reset' } | { action: 'delete' }
export interface PricingSyncPreview { prices: PricingMap, skipped: string[] }
export interface PricingDifference { id: string, provider: string, model: string, before: ModelPricing | null, after: ModelPricing | null, hasOverride: boolean }
export interface PricingPreviewPage { preview: PricingSyncPreview, items: PricingDifference[], selectable: { id: string, provider: string, model: string }[], total: number, page: number, pageSize: number, configRevision: number }
export interface PricingSaved { saved: boolean, configRevision: number }
export const getPricing = (params: PricingQuery, options: RequestOptions = {}) => request<PricingPage>({ url: '/api/admin/settings/pricing', params, ...options })
export const getPricingModel = (params: { provider: string, model: string }, options: RequestOptions = {}) => request<PricingDetail>({ url: '/api/admin/settings/pricing/model', params, ...options })
export const updatePricing = (data: { configRevision: number, provider: string, models: string[], change: PricingChange }, options: RequestOptions = {}) => request<PricingSaved>({ url: '/api/admin/settings/pricing/update', method: 'POST', data, ...options })
export const previewPricingSync = (data: { query: PricingQuery, preview?: PricingSyncPreview }, options: RequestOptions = {}) => request<PricingPreviewPage>({ url: '/api/admin/settings/pricing/sync/preview', method: 'POST', timeout: 40000, data, ...options })
export const syncPricing = (data: { configRevision: number, preview: PricingSyncPreview, models: Record<string, string[]> }, options: RequestOptions = {}) => request<PricingSaved>({ url: '/api/admin/settings/pricing/sync', method: 'POST', timeout: 45000, data, ...options })
