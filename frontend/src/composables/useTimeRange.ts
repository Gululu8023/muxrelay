import { computed, ref, watch } from 'vue'
import type { UsageRangeQuery } from '@/api/modules/usage'
import { t } from '@/i18n'
import { deploymentDateTime } from '@/utils/time'

export type TimeRange = '1h' | '24h' | '7d' | '30d' | 'today' | 'yesterday' | 'week' | 'custom'
const KEY = 'muxrelay-console-range'
const values: TimeRange[] = ['1h', '24h', '7d', '30d', 'today', 'yesterday', 'week', 'custom']
const saved = localStorage.getItem(KEY) as TimeRange | null
const range = ref<TimeRange>(saved && values.includes(saved) ? saved : 'today')
const customRange = ref({ from: Date.now() - 86400000, to: Date.now() })
watch(range, value => localStorage.setItem(KEY, value))
const durations = { '1h': 3600000, '24h': 86400000, '7d': 604800000, '30d': 2592000000 }

export const RANGE_GROUPS = computed(() => [
  { title: t('console.time.rolling'), items: (['1h', '24h', '7d', '30d'] as const).map(value => ({ value, label: t('console.time.' + value) })) },
  { title: t('console.time.calendar'), items: (['today', 'yesterday', 'week'] as const).map(value => ({ value, label: t('console.time.' + value) })) },
])
export function rangeLabel(bounds?: { start: string, end: string, timezone: string }) {
  const md = (value: string | number, timezone: string) => {
    const parts = new Intl.DateTimeFormat('en-CA', { month: '2-digit', day: '2-digit', timeZone: timezone }).formatToParts(new Date(value))
    return `${parts.find(part => part.type === 'month')!.value}-${parts.find(part => part.type === 'day')!.value}`
  }
  if (range.value === 'custom') {
    const start = deploymentDateTime(customRange.value.from), end = deploymentDateTime(customRange.value.to)
    return start && end ? `${start.slice(5, 16)} → ${end.slice(5, 16)}` : t('console.time.custom')
  }
  if (!bounds) return t('console.time.' + range.value)
  if (range.value === 'today') return t('console.time.todayBounds')
  if (range.value === 'yesterday') return t('console.time.datedBounds', { period: t('console.time.yesterday'), date: md(bounds.start, bounds.timezone) })
  if (range.value === 'week') return t('console.time.weekBounds', { date: md(bounds.start, bounds.timezone) })
  return t('console.time.' + range.value)
}

/** 自然日由服务端按部署时区解析；浏览器只计算明确时长的滚动窗口。 */
function rangeQuery(anchor: number): UsageRangeQuery {
  if (range.value === 'custom') return { startTime: new Date(customRange.value.from).toISOString(), endTime: new Date(customRange.value.to).toISOString() }
  if (range.value === 'today' || range.value === 'yesterday' || range.value === 'week') return { period: range.value, asOf: anchor }
  return { startTime: new Date(anchor - durations[range.value]).toISOString(), endTime: new Date(anchor).toISOString() }
}

// 页头选择器、列表与图表共用同一锚点；翻页与列排序不移动窗口。
const anchor = ref(Date.now())
const query = computed(() => rangeQuery(anchor.value))
const resourceKey = () => JSON.stringify([range.value, range.value === 'custom' ? customRange.value : null])
const refreshTime = () => { anchor.value = Date.now() }
watch([range, customRange], refreshTime, { flush: 'sync' })
export function useTimeRange() {
  return { range, customRange, anchor, query, refreshTime, resourceKey }
}
