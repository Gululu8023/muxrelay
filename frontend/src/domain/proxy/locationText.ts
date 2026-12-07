import type { RequestLocation } from '@/api/types/location'
import { i18n } from '@/i18n'

/**
 * 出口位置的展示文本「国家 · 地区 · 城市」。国家按 ISO 代码本地化；地区和城市只有在提供了
 * 同一检测结果的本地化名称时才翻译，否则保留英文原值（该原值也用于发往上游的请求位置）。
 */
export function locationText(location: RequestLocation, names?: { region: string, city: string }) {
  const country = new Intl.DisplayNames([i18n.global.locale.value], { type: 'region' }).of(location.country)
  return [country, names?.region ?? location.region, names?.city ?? location.city].join(' · ')
}
