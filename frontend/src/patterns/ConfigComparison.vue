<script setup lang="ts">
import { computed, onBeforeUnmount, watch } from 'vue'
import { ChevronRight } from '@lucide/vue'
import { UNotice } from '@/ui'
import { formatUsd, i18n, t } from '@/i18n'
import { formatMultiplier } from '@/domain/pricing/amounts'
import { configObject as object, sameConfig } from './mergeConfig'

/**
 * 冲突块：单项编辑、批量编辑与页面级配置共用的差异展示，只列出两侧不同的字段。
 * kind 决定内置的字段名与取值翻译；labels（按字段路径，如 'maxConcurrency'）与 format（返回 undefined 时走默认显示）可覆盖，
 * caption 替换顶部说明（空字符串不显示）。值列默认用正文字体，金额、标识等需要等宽对齐时传 mono。
 *
 * 列序统一为「左列 → 右列」，冲突核对时左列是最新值、右列是本次修改：
 *  - 三方核对（传 baseline）：数据按 before=草稿、after=最新值传入以判断取舍，显示时最新值在左。
 *    双方都改过的行（多方修改）排在最前并标出编辑前的值；只有最新值改过的字段收进折叠区，保留本次修改时一并采用。
 *  - 其他调用方按 before=左列、after=右列传入（批量为最新值 → 本次修改）。original 为批量选中时的快照，
 *    左列与快照不同的行按多方修改标出选择时的值；相同只说明当前值一致，不代表期间没有被改过。
 * compact 用于批量列表：不画表头（由列表顶部统一给出），行间不画分隔线，列宽取宿主的 --cc-columns 以便与表头对齐。
 * v-model:resolved 回传「已没有待取舍的差异」：此时保留与采用最新结果相同，宿主只需提供一个完成按钮。
 * keepHint 在仍有差异时说明保留后会提交修改，以及将覆盖多少项多方修改。
 * showAdopted 让需要核对执行效果的页面直接展示会一并采用的远端设置。
 * 多值字段（数组，且 format 未把它转成文字）按标签逐项显示：item 给出每项的名称、颜色与是否等宽，
 * 右列相对左列标出新增（+，强调色描边）与移除（删除线，排在最后）。调用方传入前应按标识排序，避免仅顺序不同被视为修改。
 */
const props = defineProps<{ before: unknown, after: unknown, baseline?: unknown, pendingSecret?: boolean, atomicFields?: readonly string[], kind?: 'settings' | 'backup' | 'pricing', fields?: readonly string[], beforeLabel?: string, afterLabel?: string, labels?: Record<string, string>, format?: (path: string[], value: unknown) => string | undefined, caption?: string, mono?: boolean, original?: unknown, keepHint?: boolean, showAdopted?: boolean, compact?: boolean, item?: (path: string[], value: unknown) => ListItem | undefined }>()
type ListItem = { label: string, color?: string, mono?: boolean }
const resolved = defineModel<boolean>('resolved', { default: false })
type Row = { path: string[], before: unknown, after: unknown, base: unknown, conflict: boolean }
type Decision = 'latest' | 'draft' | 'conflict'
function decision(before: unknown, after: unknown, base: unknown): Decision {
  if (props.baseline === undefined || sameConfig(base, after)) return 'draft'
  return sameConfig(base, before) ? 'latest' : 'conflict'
}
function field(data: unknown, key: string) {
  return object(data) && Object.hasOwn(data, key) ? data[key] : undefined
}
// 调用方只传公开配置，根字段白名单排除版本元数据与凭据，比较结果不改变草稿。
const rows = computed(() => {
  const changes: Row[] = [], adopted: Row[] = []
  function visit(before: unknown, after: unknown, base: unknown, path: string[], group?: Decision) {
    if (sameConfig(before, after)) return
    if (object(before) || object(after)) {
      const left = object(before) ? before : {}, right = object(after) ? after : {}
      const keys = path.length === 0 && props.fields ? props.fields : [...new Set([...Object.keys(left), ...Object.keys(right)])]
      // 整组删除或跨模式替换时，仍展示子字段，取舍按整组决定。
      if (!group && (!object(before) || !object(after) || props.atomicFields?.includes(path.join('.'))))
        group = decision(before, after, base)
      if (keys.length) {
        for (const key of keys) visit(field(left, key), field(right, key), field(base, key), [...path, key], group)
        return
      }
    }
    const choice = group ?? decision(before, after, base)
    const rows = choice === 'latest' ? adopted : changes
    // 整组取舍时仍逐行展示，但只标记保留后确实会被覆盖的远端改动。
    rows.push({ path, before, after, base, conflict: choice === 'conflict' && !sameConfig(base, after) })
  }
  visit(props.before, props.after, props.baseline, [])
  return { changes, adopted }
})
const threeWay = computed(() => props.baseline !== undefined)
const at = (value: unknown, path: string[]) => path.reduce<unknown>((current, key) => field(current, key), value)
// 多方修改：三方核对时双方都改过；批量时最新值与选中时的快照不同
const marked = (row: Row) => threeWay.value ? row.conflict : props.original !== undefined && !sameConfig(at(props.original, row.path), row.before)
const origin = (row: Row) => threeWay.value ? row.base : at(props.original, row.path)
// 多方修改的行排在最前，其余保持字段顺序
const listed = computed(() => [...rows.value.changes.filter(marked), ...rows.value.changes.filter(row => !marked(row))])
const conflicts = computed(() => rows.value.changes.filter(marked).length)
const left = (row: Row) => threeWay.value ? row.after : row.before
const right = (row: Row) => threeWay.value ? row.before : row.after
const leftHeader = computed(() => threeWay.value ? props.afterLabel ?? t('console.comparison.latest') : props.beforeLabel ?? t('console.comparison.draft'))
const rightHeader = computed(() => threeWay.value ? props.beforeLabel ?? t('console.comparison.draft') : props.afterLabel ?? t('console.comparison.latest'))
watch(() => !rows.value.changes.length && !props.pendingSecret, value => { resolved.value = value }, { immediate: true })
onBeforeUnmount(() => { resolved.value = false })
function label(path: string[]) {
  const custom = props.labels?.[path.join('.')]
  if (custom) return custom
  return path.map((part, index) => {
    // 映射里的模型名属于用户值，不能当作翻译 key。
    if (index > 0 && ['modelMappings', 'anthropicModelMappings'].includes(path[0]!)) return part
    const namespaces = props.kind === 'pricing' ? ['console.pricing.bands.', 'console.pricing.prices.'] : props.kind === 'backup' ? ['console.backup.fields.'] : ['console.settings.fields.', 'console.settings.weights.', 'console.settings.windows.', 'console.settings.location.', 'console.key.profile.']
    const key = ['console.comparison.fields.', ...namespaces].map(prefix => prefix + part).find(key => i18n.global.te(key))
    return key ? t(key) : part
  }).join(' / ')
}
// 颜色字段显示色块与 6 位色值，透明度不单独展示
function swatch(path: string[], value: unknown) {
  return path[path.length - 1] === 'color' && typeof value === 'string' && /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(value) ? value : undefined
}
// 多值字段：format 返回文字时按文字显示（如空列表的说明），否则逐项转换为标签
function list(path: string[], value: unknown) {
  if (!Array.isArray(value) || props.format?.(path, value) !== undefined) return undefined
  return value.map(entry => ({ key: JSON.stringify(entry), ...(props.item?.(path, entry) ?? { label: display(path, entry) }) }))
}
// 右列相对左列的增减：保留项按右列顺序，移除项排在最后
function changed(path: string[], from: unknown, to: unknown) {
  const next = list(path, to)!, previous = list(path, from) ?? []
  const keys = new Set(previous.map(entry => entry.key)), kept = new Set(next.map(entry => entry.key))
  return [...next.map(entry => ({ ...entry, state: keys.has(entry.key) ? '' : 'is-added' })), ...previous.filter(entry => !kept.has(entry.key)).map(entry => ({ ...entry, state: 'is-removed' }))]
}
function text(path: string[], value: unknown) {
  const items = list(path, value)
  return items ? (items.length ? items.map(entry => entry.label).join('、') : t('console.comparison.unset')) : display(path, value)
}
function display(path: string[], value: unknown): string {
  const custom = props.format?.(path, value)
  if (custom !== undefined) return custom
  if (value === null || value === undefined || value === '') return t('console.comparison.unset')
  if (typeof value === 'boolean') return t(value ? 'console.audit.yes' : 'console.audit.no')
  if (swatch(path, value)) return String(value).slice(0, 7).toUpperCase()
  const field = path[path.length - 1]
  if (props.kind === 'pricing' && path[0] === 'bands' && typeof value === 'string' && /^\d+(?:\.\d+)?$/.test(value)) return formatUsd(value, 'exact')
  if (field === 'multiplierBps' && typeof value === 'number') return formatMultiplier(value) + '×'
  const namespace = field === 'rotationStrategy' ? 'console.settings.strategy.' : field === 'openaiAccountAffinity' || field === 'anthropicAccountAffinity' ? 'console.settings.affinity.' : field === 'versionMode' ? 'console.key.profile.' : 'console.comparison.values.'
  const key = namespace + String(value)
  if (typeof value === 'string' && i18n.global.te(key)) return t(key)
  return Array.isArray(value) ? value.map(item => display(path, item)).join(', ') : String(value)
}
</script>
<template>
  <div class="cc" :class="{ 'is-mono': mono, 'is-compact': compact }">
    <template v-if="!rows.changes.length && !pendingSecret">
      <slot v-if="threeWay" name="applied"><UNotice tone="ok">{{ t('console.reconcile.applied') }}</UNotice></slot>
      <p v-else-if="!rows.adopted.length" class="faint">{{ t('console.comparison.same') }}</p>
    </template>
    <template v-if="rows.changes.length">
      <p v-if="caption !== '' && !compact" class="cc__caption">{{ caption ?? t(kind === 'pricing' ? 'console.comparison.pricingHint' : 'console.comparison.hint') }}</p>
      <div v-if="!compact" class="cc__row cc__head"><span>{{ t('console.comparison.field') }}</span><span>{{ leftHeader }}</span><span /><span>{{ rightHeader }}</span></div>
      <div v-for="row in listed" :key="JSON.stringify(row.path)" class="cc__row" :class="{ 'is-marked': marked(row) }">
        <span class="cc__label">{{ label(row.path) }}<span v-if="marked(row)" class="cc__tag">{{ t('console.reconcile.bothChanged') }}</span></span>
        <span v-if="list(row.path, left(row))" class="cc__value cc__chips"><span v-for="entry in list(row.path, left(row))" :key="entry.key" class="cc__chip" :class="{ 'is-mono': entry.mono }"><i v-if="entry.color" class="cc__dot" :style="{ '--g': entry.color }" />{{ entry.label }}</span><span v-if="!list(row.path, left(row))!.length" class="faint">{{ t('console.comparison.unset') }}</span></span>
        <span v-else class="cc__value"><i v-if="swatch(row.path, left(row))" class="cc__sw" :style="{ background: swatch(row.path, left(row)) }" />{{ display(row.path, left(row)) }}</span>
        <span class="cc__arrow" aria-hidden="true">→</span>
        <span v-if="list(row.path, right(row))" class="cc__value cc__chips"><span v-for="entry in changed(row.path, left(row), right(row))" :key="entry.key + entry.state" class="cc__chip" :class="[entry.state, { 'is-mono': entry.mono }]" :title="entry.state ? t(entry.state === 'is-added' ? 'console.comparison.added' : 'console.comparison.removed') : undefined"><template v-if="entry.state === 'is-added'">+</template><i v-if="entry.color" class="cc__dot" :style="{ '--g': entry.color }" />{{ entry.label }}</span><span v-if="!list(row.path, right(row))!.length" class="faint">{{ t('console.comparison.unset') }}</span></span>
        <span v-else class="cc__value"><i v-if="swatch(row.path, right(row))" class="cc__sw" :style="{ background: swatch(row.path, right(row)) }" />{{ display(row.path, right(row)) }}</span>
        <span v-if="marked(row)" class="cc__was">{{ t(threeWay ? 'console.comparison.beforeEdit' : 'console.comparison.whenSelected', { value: text(row.path, origin(row)) }) }}</span>
      </div>
    </template>
    <details v-if="rows.adopted.length && (showAdopted || rows.changes.length || pendingSecret)" :open="showAdopted" class="cc__more">
      <summary><ChevronRight :size="14" class="cc__chev" />{{ t('console.reconcile.adopted', { count: rows.adopted.length }) }}</summary>
      <div v-for="row in rows.adopted" :key="JSON.stringify(row.path)" class="cc__row">
        <span class="cc__label">{{ label(row.path) }}</span>
        <span v-if="list(row.path, row.after)" class="cc__value cc__chips"><span v-for="entry in list(row.path, row.after)" :key="entry.key" class="cc__chip" :class="{ 'is-mono': entry.mono }"><i v-if="entry.color" class="cc__dot" :style="{ '--g': entry.color }" />{{ entry.label }}</span><span v-if="!list(row.path, row.after)!.length" class="faint">{{ t('console.comparison.unset') }}</span></span>
        <span v-else class="cc__value"><i v-if="swatch(row.path, row.after)" class="cc__sw" :style="{ background: swatch(row.path, row.after) }" />{{ display(row.path, row.after) }}</span>
        <span />
        <span class="cc__value faint">{{ t('console.reconcile.unchanged') }}</span>
      </div>
    </details>
    <slot v-if="keepHint && rows.changes.length" name="keepHint" :conflicts="conflicts">
      <p class="faint cc__note">{{ conflicts ? t('console.reconcile.keepOverwrite', { count: conflicts }) : t('console.reconcile.keepHint') }}</p>
    </slot>
  </div>
</template>
<style scoped>
/* 列宽：配置项约 28%，两个值列等宽，中间是箭头；批量由宿主传 --cc-columns 与列表顶部的表头对齐 */
.cc { --cc-cols: var(--cc-columns, minmax(0, 28%) minmax(0, 1fr) 20px minmax(0, 1fr)); max-height: 360px; overflow: auto; margin: var(--space-3) 0; font-size: var(--text-sm); }
.cc__caption { margin: 0 0 var(--space-2); color: var(--text-2); }
.cc__row { display: grid; grid-template-columns: var(--cc-cols); column-gap: var(--space-2); align-items: start; padding: var(--space-2); border-bottom: 1px solid var(--line); }
.cc__head { position: sticky; top: 0; z-index: 1; background: var(--surface); color: var(--text-2); font-size: var(--text-xs); font-weight: 600; }
.cc__row.is-marked { background: var(--warn-soft); }
.cc__label { font-weight: 500; overflow-wrap: anywhere; }
.cc__tag { margin-left: 6px; color: var(--warn); font-size: var(--text-xs); font-weight: 600; white-space: nowrap; }
/* 正则中的连续空格有匹配含义，标签和编辑前的值都须保留。 */
.cc__value, .cc__was { min-width: 0; overflow-wrap: anywhere; white-space: pre-wrap; }
.is-mono .cc__value { font-family: var(--font-mono); }
.cc__arrow { color: var(--text-3); text-align: center; }
.cc__was { grid-column: 2 / -1; margin-top: 2px; color: var(--text-2); font-size: var(--text-xs); }
.cc__sw { display: inline-block; width: 12px; height: 12px; margin-right: 6px; border-radius: 3px; vertical-align: -1px; box-shadow: inset 0 0 0 1px rgb(0 0 0 / 10%); }
/* 多值字段的标签：分组带色点，模型等标识用等宽字体；新增描边并加「+」，移除加删除线 */
.cc__chips { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; }
.cc__chip { display: inline-flex; align-items: center; gap: 5px; max-width: 100%; padding: 1px 7px; border-radius: var(--radius-sm); background: var(--surface-2); font-size: var(--text-xs); line-height: 1.7; overflow-wrap: anywhere; }
.cc__chip.is-mono { font-family: var(--font-mono); }
.cc__chip.is-added { box-shadow: inset 0 0 0 1px var(--accent); color: var(--accent-text); }
.cc__chip.is-removed { color: var(--text-3); text-decoration: line-through; }
.cc__dot { flex: none; width: 8px; height: 8px; border-radius: 2px; background: var(--g); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 8%); }
.cc__more summary { display: flex; align-items: center; gap: 4px; padding: var(--space-2); color: var(--text-2); font-size: var(--text-xs); cursor: pointer; list-style: none; }
.cc__more summary::-webkit-details-marker { display: none; }
.cc__chev { flex: none; transition: transform var(--dur-fast) var(--ease); }
.cc__more[open] .cc__chev { transform: rotate(90deg); }
.cc__note { margin: var(--space-2) 0 0; font-size: var(--text-xs); }
/* 批量列表：行间不画分隔线，左右不留内边距，与条目名称和表头左缘对齐 */
.is-compact .cc__row { padding: 3px 0; border-bottom: 0; }
.is-compact .cc__row.is-marked { padding: 3px var(--space-1); margin: 0 calc(var(--space-1) * -1); border-radius: var(--radius-sm); }
</style>
