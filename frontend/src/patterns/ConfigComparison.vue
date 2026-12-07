<script setup lang="ts">
import { computed } from 'vue'
import { formatUsd, i18n, t } from '@/i18n'

const props = defineProps<{ before: unknown, after: unknown, kind: 'settings' | 'backup' | 'pricing', fields?: readonly string[], beforeLabel?: string, afterLabel?: string }>()
type Row = { path: string[], before: unknown, after: unknown }
const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value)
// 调用方只传公开配置，根字段白名单排除版本元数据与凭据，比较结果不改变草稿。
const rows = computed(() => {
  const result: Row[] = []
  function visit(before: unknown, after: unknown, path: string[]) {
    if (object(before) || object(after)) {
      const left = object(before) ? before : {}, right = object(after) ? after : {}
      const keys = path.length === 0 && props.fields ? props.fields : [...new Set([...Object.keys(left), ...Object.keys(right)])]
      for (const key of keys) visit(left[key], right[key], [...path, key])
    } else if (Array.isArray(before) && Array.isArray(after) ? JSON.stringify(before) !== JSON.stringify(after) : !Object.is(before, after)) result.push({ path, before, after })
  }
  visit(props.before, props.after, [])
  return result
})
function label(path: string[]) {
  return path.map((part, index) => {
    // 映射里的模型名属于用户值，不能当作翻译 key。
    if (index > 0 && ['modelMappings', 'anthropicModelMappings'].includes(path[0]!)) return part
    const namespaces = props.kind === 'pricing' ? ['console.pricing.bands.', 'console.pricing.prices.'] : props.kind === 'backup' ? ['console.backup.fields.'] : ['console.settings.fields.', 'console.settings.weights.', 'console.settings.windows.', 'console.settings.location.', 'console.key.profile.']
    const key = ['console.comparison.fields.', ...namespaces].map(prefix => prefix + part).find(key => i18n.global.te(key))
    return key ? t(key) : part
  }).join(' / ')
}
function display(path: string[], value: unknown): string {
  if (value === null || value === undefined || value === '') return t('console.comparison.unset')
  if (typeof value === 'boolean') return t(value ? 'console.audit.yes' : 'console.audit.no')
  const field = path[path.length - 1]
  if (props.kind === 'pricing' && path[0] === 'bands' && typeof value === 'string' && /^\d+(?:\.\d+)?$/.test(value)) return formatUsd(value, 'exact')
  if (field === 'multiplierBps' && typeof value === 'number') return String(value / 10000) + '×'
  const namespace = field === 'rotationStrategy' ? 'console.settings.strategy.' : field === 'openaiAccountAffinity' || field === 'anthropicAccountAffinity' ? 'console.settings.affinity.' : field === 'versionMode' ? 'console.key.profile.' : 'console.comparison.values.'
  const key = namespace + String(value)
  if (typeof value === 'string' && i18n.global.te(key)) return t(key)
  return Array.isArray(value) ? value.map(item => display(path, item)).join(', ') : String(value)
}
</script>
<template>
  <div class="cc">
    <p v-if="!rows.length" class="faint">{{ t('console.comparison.same') }}</p>
    <table v-else>
      <caption>{{ t(kind === 'pricing' ? 'console.comparison.pricingHint' : 'console.comparison.hint') }}</caption>
      <thead><tr><th scope="col">{{ t('console.comparison.field') }}</th><th scope="col">{{ beforeLabel ?? t('console.comparison.draft') }}</th><th scope="col">{{ afterLabel ?? t('console.comparison.latest') }}</th></tr></thead>
      <tbody><tr v-for="row in rows" :key="JSON.stringify(row.path)"><th scope="row">{{ label(row.path) }}</th><td>{{ display(row.path, row.before) }}</td><td>{{ display(row.path, row.after) }}</td></tr></tbody>
    </table>
  </div>
</template>
<style scoped>
.cc { max-height: 360px; overflow: auto; margin: var(--space-3) 0; font-size: var(--text-sm); }
table { width: 100%; border-collapse: collapse; text-align: left; }
caption { text-align: left; color: var(--text-2); padding-bottom: var(--space-2); }
th, td { padding: var(--space-2); border-bottom: 1px solid var(--line); vertical-align: top; overflow-wrap: anywhere; white-space: pre-wrap; }
thead th { position: sticky; top: 0; background: var(--surface); }
tbody th { width: 40%; font-weight: 500; }
td { width: 30%; font-family: var(--font-mono); }
</style>
