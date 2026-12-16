<script setup lang="ts" generic="T extends { id: string }">
import { ArrowDown, ArrowUp, ChevronDown, ChevronsUpDown } from '@lucide/vue'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import UCheckbox from './UCheckbox.vue'
import USkeleton from './USkeleton.vue'
import { t } from '@/i18n'
import { KIND_ALIGN } from './types'
import type { TableColumn } from './types'

/**
 * 通用表格：结构、选择、排序、行内展开、加载与空状态，不含业务。
 * 单元格通过具名插槽 `cell-<列 key>` 自定义。
 * expandable：首列出现展开箭头，展开内容通过 `expanded` 插槽渲染在该行下方。
 * 点击行触发 row-click，行内控件需自行 stopPropagation。整行点击只用于展开/折叠或查看只读详情；
 * 编辑等会改动数据的弹窗必须由操作列按钮触发，列表设 interactive=false，避免随手点行就弹出编辑窗口。
 * rowHeight 覆盖行高；nowrap 列不截断。
 * 列宽：每列的 width / minWidth 是基准宽度。容器比基准总宽更宽时，剩余空间按基准比例分给所有内容列，
 * 勾选、展开与操作列保持固定宽度；更窄时按基准宽度排布，容器内横向滚动。
 * 不交给浏览器分配：table-layout: fixed 会把剩余宽度全部给没设 width 的那一列（通常是名称列），其他列挤在右侧。
 * 对齐由列的 kind 决定（见 types.ts）；行用隔行差色区分上下边界，不画行分隔线。
 */
const props = withDefaults(defineProps<{
  columns: TableColumn[]
  rows: T[]
  loading?: boolean
  selectable?: boolean
  selected?: Set<string>
  allSelected?: boolean
  someSelected?: boolean
  expandable?: boolean
  expanded?: Set<string>
  sortKey?: string | null
  sortDir?: 'asc' | 'desc'
  /** false 时整行不可点击，只取消手型光标；悬停高亮保留，用于在宽表格中对齐同一行，与行是否可点击无关 */
  interactive?: boolean
  /** 行高档位：single 取 --row-h；double 取 --row-h-2（名称有第二行或有上下两行数据时用） */
  rowTier?: 'single' | 'double'
  /** 覆盖行高（兼容旧用法，优先于 rows） */
  rowHeight?: string
  /** 返回 true 的行整体淡化（停用的资源）；操作列保持原样，便于直接启用 */
  rowDim?: (row: T) => boolean
  /** 返回 false 的行禁用勾选框（不满足批量操作条件），未提供时全部可选 */
  rowSelectable?: (row: T) => boolean
}>(), { interactive: true, rowTier: 'single' })

const emit = defineEmits<{
  rowClick: [row: T]
  toggle: [id: string]
  toggleAll: []
  toggleExpand: [id: string]
  sort: [key: string]
}>()

const colCount = computed(() => props.columns.length + (props.selectable ? 1 : 0) + (props.expandable ? 1 : 0))

const root = ref<HTMLElement | null>(null)
const containerWidth = ref(0)
// 首尾列外侧边距（--table-edge，缺省 20px）比普通单元格内边距（--space-3，12px）宽；
// 宽度固定的首尾列（勾选/展开列、操作列）需要补上差额，否则内容区被挤窄、操作按钮溢出成省略号。
const CELL_PAD = 12, DEFAULT_EDGE = 20
const edgeExtra = ref(DEFAULT_EDGE - CELL_PAD)
function measureEdge() {
  if (!root.value) return
  const edge = Number.parseFloat(getComputedStyle(root.value).getPropertyValue('--table-edge'))
  edgeExtra.value = (Number.isNaN(edge) ? DEFAULT_EDGE : edge) - CELL_PAD
}
let observer: ResizeObserver | undefined
onMounted(() => {
  observer = new ResizeObserver(([entry]) => { containerWidth.value = entry!.contentRect.width; measureEdge() })
  if (root.value)
    observer.observe(root.value)
})
onBeforeUnmount(() => observer?.disconnect())

/** 列的基准宽度：px 直接取值，百分比按容器宽换算，未设置的取 120 */
function basisOf(c: TableColumn): number {
  const v = c.width ?? c.minWidth
  if (v?.endsWith('px'))
    return Number.parseFloat(v)
  if (v?.endsWith('%'))
    return (containerWidth.value * Number.parseFloat(v)) / 100
  return 120
}
const layout = computed(() => {
  const extra = edgeExtra.value
  // 有勾选或展开列时它们是首列，差额补在这里；否则补在首个内容列
  const lead = (props.expandable ? 40 : 0) + (props.selectable ? 44 : 0) + (props.expandable || props.selectable ? extra : 0)
  const isFixed = (c: TableColumn) => c.kind === 'actions'
  const edgeOf = (i: number) => ((i === 0 && !props.expandable && !props.selectable) ? extra : 0) + (i === props.columns.length - 1 ? extra : 0)
  const basis = props.columns.map((c, i) => basisOf(c) + edgeOf(i))
  const fixed = lead + props.columns.reduce((s, c, i) => s + (isFixed(c) ? basis[i]! : 0), 0)
  const flex = props.columns.reduce((s, c, i) => s + (isFixed(c) ? 0 : basis[i]!), 0)
  const scale = containerWidth.value && flex ? Math.max(1, (containerWidth.value - fixed) / flex) : 1
  const widths = props.columns.map((c, i) => (isFixed(c) ? basis[i]! : basis[i]! * scale))
  return { widths, total: lead + widths.reduce((s, w) => s + w, 0) }
})
const isOpen = (id: string) => !!props.expanded?.has(id)
const alignOf = (c: TableColumn) => c.align ?? KIND_ALIGN[c.kind ?? 'text']

function cellValue(row: T, key: string) {
  return (row as Record<string, unknown>)[key] as string | number | null | undefined
}
</script>

<template>
  <div ref="root" class="u-table" :class="{ 'is-static': !interactive }" :style="rowHeight ? { '--row-h': rowHeight } : rowTier === 'double' ? { '--row-h': 'var(--row-h-2)' } : undefined">
    <table :style="{ width: `${layout.total}px` }">
      <colgroup>
        <col v-if="expandable" :style="{ width: `${40 + edgeExtra}px` }">
        <col v-if="selectable" :style="{ width: `${44 + (expandable ? 0 : edgeExtra)}px` }">
        <col v-for="(c, i) in columns" :key="c.key" :style="{ width: `${layout.widths[i]}px` }">
      </colgroup>
      <thead>
        <tr>
          <th v-if="expandable" class="is-check" />
          <th v-if="selectable" class="is-check">
            <UCheckbox
              :label="t('console.selectAll')" :model-value="!!allSelected" :indeterminate="!allSelected && !!someSelected" :disabled="loading"
              @update:model-value="emit('toggleAll')"
            />
          </th>
          <th v-for="c in columns" :key="c.key" :style="{ textAlign: alignOf(c) }" :title="c.hint" :aria-sort="sortKey === c.key ? (sortDir === 'asc' ? 'ascending' : 'descending') : undefined">
            <button v-if="c.sortable" type="button" class="u-table__sort" @click="emit('sort', c.key)">
              {{ c.label }}
              <ArrowUp v-if="sortKey === c.key && sortDir === 'asc'" :size="12" />
              <ArrowDown v-else-if="sortKey === c.key" :size="12" />
              <ChevronsUpDown v-else :size="12" class="faint" />
            </button>
            <template v-else>{{ c.label }}</template>
          </th>
        </tr>
      </thead>
      <tbody v-if="loading">
        <tr v-for="n in 8" :key="n" class="is-skeleton">
          <td v-if="expandable" />
          <td v-if="selectable" />
          <td v-for="c in columns" :key="c.key"><USkeleton :width="`${50 + ((n * 17 + c.key.length * 13) % 40)}%`" /></td>
        </tr>
      </tbody>
      <tbody v-else-if="rows.length">
        <template v-for="(row, i) in rows" :key="row.id">
          <tr
            tabindex="0" :class="{ 'is-alt': i % 2 === 1, 'is-dim': rowDim?.(row), 'is-open': isOpen(row.id), 'is-selected': selected?.has(row.id) }"
            :aria-expanded="expandable ? isOpen(row.id) : undefined"
            @click="emit('rowClick', row)" @keydown.enter="emit('rowClick', row)"
          >
            <td v-if="expandable" class="is-check">
              <button type="button" class="u-table__expander" :aria-label="t(isOpen(row.id) ? 'console.collapse' : 'console.expand')" @click.stop="emit('toggleExpand', row.id)">
                <ChevronDown :size="15" :class="{ 'is-rotated': !isOpen(row.id) }" />
              </button>
            </td>
            <td v-if="selectable" class="is-check">
              <UCheckbox :label="t('console.selectRow')" :model-value="!!selected?.has(row.id)" :disabled="rowSelectable ? !rowSelectable(row) : false" @update:model-value="emit('toggle', row.id)" />
            </td>
            <td v-for="c in columns" :key="c.key" :class="{ 'is-nowrap': c.nowrap, 'is-num': c.kind === 'number', 'is-actions': c.kind === 'actions' }" :style="{ textAlign: alignOf(c) }">
              <slot :name="`cell-${c.key}`" :row="row">{{ cellValue(row, c.key) }}</slot>
            </td>
          </tr>
          <tr v-if="expandable && isOpen(row.id)" class="u-table__expand-row">
            <td :colspan="colCount" class="u-table__expand-cell">
              <div class="u-table__panel"><slot name="expanded" :row="row" /></div>
            </td>
          </tr>
        </template>
      </tbody>
    </table>
    <div v-if="!loading && !rows.length" class="u-table__empty"><slot name="empty" /></div>
  </div>
</template>

<style scoped>
.u-table { overflow: auto; min-height: 0; }
table { min-width: 100%; border-collapse: separate; border-spacing: 0; table-layout: fixed; }
thead th {
  position: sticky; top: 0; z-index: var(--z-sticky); height: 36px; padding: 0 var(--space-3);
  /* 表头吸顶需要不透明底色；放在非白底容器（如展开区）时由容器通过 --table-head-bg 指定 */
  background: var(--table-head-bg, var(--surface)); border-bottom: 1px solid var(--line);
  color: var(--text-2); font-size: var(--text-sm); font-weight: 600; text-align: left; white-space: nowrap;
}
/* 列表正文：500 字重、正文色。微软雅黑在 400 下偏细偏灰，列表扫读吃力；
   等宽文本（时间、ID、模型名）比正文小一档，避免等宽字形比中文显得更大更宽；数字列再加重一档 */
tbody td {
  height: var(--row-h); padding: 0 var(--space-3); font-weight: 500; color: var(--text);
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap; vertical-align: middle;
}
/* 首尾列的外侧内边距：默认 20px，与列表面板的标题、工具栏、分页共用同一条左右边线；
   放在卡片里时由 UCard 设为卡片内边距，表格内容与卡片标题、右上角控件对齐 */
thead th:first-child, tbody td:first-child { padding-left: var(--table-edge, var(--space-5)); }
thead th:last-child, tbody td:last-child { padding-right: var(--table-edge, var(--space-5)); }
tbody tr { cursor: pointer; transition: background var(--dur-fast) var(--ease); }
/* 层级：隔行底色 < 悬停 < 选中 / 展开 */
tbody tr.is-alt { background: var(--row-alt); }
tbody tr:hover { background: var(--surface-hover); }
tbody td.is-num { font-variant-numeric: tabular-nums; font-weight: 600; }
tbody td :deep(.mono) { font-size: var(--text-sm); }
tbody tr.is-dim > td:not(.is-actions):not(.is-check) { opacity: 0.5; }
tbody tr.is-selected { background: var(--accent-soft); }
/* 展开的行与展开区同底色并共用左侧强调竖线，连成一体 */
tbody tr.is-open { background: var(--expand-bg); }
tbody tr.is-open.is-selected { background: var(--accent-soft); }
tbody tr.is-open > td:first-child { box-shadow: inset 3px 0 0 var(--accent); }
tbody tr.is-skeleton { cursor: default; }
tbody tr.is-skeleton:hover { background: none; }
tbody tr.is-skeleton:nth-child(even) { background: var(--row-alt); }
tbody tr:focus-visible { outline-offset: -2px; }
.is-check { padding-right: 0 !important; }
tbody td.is-nowrap { overflow: visible; text-overflow: clip; }
.u-table__expander { display: grid; place-items: center; width: 26px; height: 26px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text-3); cursor: pointer; }
.u-table__expander:hover { background: var(--surface-2); color: var(--text); }
.u-table__expander svg { transition: transform var(--dur-fast) var(--ease); }
.u-table__expander .is-rotated { transform: rotate(-90deg); }
.u-table__expand-row, .u-table__expand-row:hover { cursor: default; background: none; }
/* 展开区：与展开行同底色 + 左侧强调竖线；底部用较深分隔线与下一行断开（下一行可能是同色系的隔行灰底） */
tbody td.u-table__expand-cell {
  height: auto; padding: 0; white-space: normal; overflow: visible;
  background: var(--expand-bg);
  border-bottom: 1px solid var(--line-strong);
  box-shadow: inset 3px 0 0 var(--accent);
}
.u-table__panel { padding: var(--space-4) var(--space-4) var(--space-4) var(--space-5); }
.u-table__sort {
  display: inline-flex; align-items: center; gap: 4px; padding: 0; border: 0; background: none;
  color: inherit; font: inherit; cursor: pointer;
}
.u-table__sort:hover { color: var(--text); }
.is-static tbody tr { cursor: default; }
.u-table__empty:empty { display: none; }
</style>
