/** 语义色调：状态与强调，组件库内通用。 */
export type Tone = 'neutral' | 'ok' | 'warn' | 'danger' | 'info' | 'accent'

export interface MenuItem {
  key: string
  label: string
  icon?: object
  /** 破坏性操作用红色呈现 */
  danger?: boolean
  disabled?: boolean
  /** 提供 checked 时渲染为可勾选项（如列设置），选择后菜单保持打开 */
  checked?: boolean
  /** 分隔线：出现在该项之前 */
  divider?: boolean
}

/**
 * 列的语义类型，决定对齐方式（表头与内容一致），全站列表统一按类型取，不逐列挑对齐：
 *  text   名称、文本、圆点状态（长短不一，左对齐让圆点上下对齐）        → 左
 *  time   绝对与相对时间（等宽字体保证位数对齐）                        → 左
 *  tag    胶囊、图标、色块（视觉上是一个整体）                          → 居中
 *  number 数量、金额、耗时、百分比、已用 / 上限（等宽数字）             → 右
 *  actions 行操作图标组                                               → 右
 */
export type ColumnKind = 'text' | 'time' | 'tag' | 'number' | 'actions'

export interface TableColumn {
  key: string
  label: string
  /** 基准宽度（px 或 %）；容器更宽时按基准比例分配剩余空间（操作列除外） */
  width?: string
  /** 与 width 同义的基准宽度，保留给名称等内容列，语义上表示「至少这么宽」 */
  minWidth?: string
  /** true 时单元格不截断、不省略号（时间等必须完整显示的列） */
  nowrap?: boolean
  /** 语义类型，默认 text；对齐由类型决定 */
  kind?: ColumnKind
  /** 仅在类型规则不适用时覆盖对齐（如复合单元格） */
  align?: 'left' | 'center' | 'right'
  sortable?: boolean
  /** 表头悬停说明，用于口径需要解释的统计列 */
  hint?: string
}

export const KIND_ALIGN: Record<ColumnKind, 'left' | 'center' | 'right'> = {
  text: 'left',
  time: 'left',
  tag: 'center',
  number: 'right',
  actions: 'right',
}

export interface ChartSeries {
  name: string
  /** CSS 颜色或变量，如 var(--accent) */
  color: string
  /** null 保留观测缺口，不能在曲线或提示中替换为零。 */
  values: (number | null)[]
  fill?: boolean
  /** right：用右侧独立坐标轴。量级相差很大的系列（如输出约为输入的 1/250）放同一轴会被压成平线 */
  axis?: 'left' | 'right'
  /** bar：柱状；同一 stack 名的柱子堆叠（如输入 + 缓存），不同 stack 并排。默认 line（面积线） */
  type?: 'line' | 'bar'
  stack?: string
  /** 虚线（如「无缓存估算」这类参考线），不填充 */
  dashed?: boolean
}

/** 行内操作图标的固定着色映射：页面直接引用，不要各自挑颜色。更多菜单（…）保持中性灰。 */
export const ACTION_TONE = {
  edit: 'info',
  delete: 'danger',
  toggle: 'warn',
  test: 'ok',
  use: 'accent',
  more: 'neutral',
} as const
export type ActionTone = typeof ACTION_TONE[keyof typeof ACTION_TONE]
