import type { CodexPrivacyPolicy, PrivacyRule } from '@/api/modules/privacy'
import { sameConfig } from '@/patterns/mergeConfig'

/**
 * Codex 隐私策略的三方合并：原始版本（草稿的底稿）、我的草稿、服务器最新版本。
 *  - 内容以整条规则为单位按 ID 合并；步骤没有独立 ID 且前后关联，不做步骤级合并
 *  - 只有一方改动的取改动方；双方改成相同结果直接采用；双方改得不同、一方删除另一方修改，交给操作者选择
 *  - 全局开关与失败处理方式按同一规则逐项合并
 *  - 顺序：原有规则只有一方调整相对顺序时自动保留该调整；按内容取舍排出两种顺序，只有结果不同才需要整体选择
 * 人工确认后按核对的版本提交一次；普通保存遇到版本过期时，自动重提还需确认执行语义不冲突。
 */
export type MergeSide = 'mine' | 'theirs'
export type MergeConflictKind = 'modified' | 'deletedByMe' | 'deletedByThem' | 'field'
export interface MergeConflict {
  /** 规则 ID，全局设置为字段名（enabled / onError） */
  id: string
  kind: MergeConflictKind
  mine: unknown
  theirs: unknown
}
export interface PolicyMerge {
  conflicts: MergeConflict[]
  resolve: (choices: Record<string, MergeSide>) => { mine: CodexPrivacyPolicy, theirs: CodexPrivacyPolicy, orderConflict: boolean }
}

export function mergePolicy(base: CodexPrivacyPolicy, mine: CodexPrivacyPolicy, theirs: CodexPrivacyPolicy): PolicyMerge {
  const conflicts: MergeConflict[] = []
  const byId = (rules: PrivacyRule[]) => new Map(rules.map(rule => [rule.id, rule]))
  const B = byId(base.rules), M = byId(mine.rules), T = byId(theirs.rules)

  // 每个 ID 的合并结果：固定值（规则或 null 表示删除）或待选择的冲突
  const fixed = new Map<string, PrivacyRule | null>()
  const pending = new Map<string, { mine: PrivacyRule | null, theirs: PrivacyRule | null }>()
  for (const id of new Set([...B.keys(), ...M.keys(), ...T.keys()])) {
    const b = B.get(id), m = M.get(id) ?? null, th = T.get(id) ?? null
    const mineChanged = b ? !sameConfig(m, b) : !!m, theirsChanged = b ? !sameConfig(th, b) : !!th
    if (!mineChanged) fixed.set(id, th)
    else if (!theirsChanged || sameConfig(m, th)) fixed.set(id, m)
    else {
      // 原始版本中没有的同一 ID 只可能是双方各自带入，按「双方修改」处理
      const kind: MergeConflictKind = m && th ? 'modified' : m ? 'deletedByThem' : 'deletedByMe'
      conflicts.push({ id, kind, mine: m, theirs: th })
      pending.set(id, { mine: m, theirs: th })
    }
  }
  const fields = (['enabled', 'onError'] as const).map(key => {
    const b = base[key], m = mine[key], th = theirs[key]
    if (m === b || m === th) return { key, value: m === b ? th : m, conflict: false }
    if (th === b) return { key, value: m, conflict: false }
    conflicts.push({ id: key, kind: 'field', mine: m, theirs: th })
    return { key, value: m, conflict: true }
  })

  // 原有规则（三方都存在）的相对顺序
  const sequence = (rules: PrivacyRule[]) => rules.map(rule => rule.id).filter(id => B.has(id) && M.has(id) && T.has(id))
  const baseSeq = sequence(base.rules), mineSeq = sequence(mine.rules), theirsSeq = sequence(theirs.rules)
  const mineMoved = !sameConfig(mineSeq, baseSeq), theirsMoved = !sameConfig(theirsSeq, baseSeq)
  const commonConflict = mineMoved && theirsMoved && !sameConfig(mineSeq, theirsSeq)

  function resolve(choices: Record<string, MergeSide>) {
    const result = new Map(fixed)
    for (const [id, sides] of pending) result.set(id, choices[id] === 'mine' ? sides.mine : sides.theirs)
    function arrange(preferred: CodexPrivacyPolicy, other: CodexPrivacyPolicy) {
      // 同一位置的新增取舍不能覆盖原有规则的单方调序。
      const preferMine = commonConflict ? preferred === mine : mineMoved
      const ids = [...(preferMine ? mineSeq : theirsSeq)]
      function insert(rules: PrivacyRule[], sharedOnly = false) {
        let position = 0
        for (const { id } of rules) {
          if (!result.get(id)) continue
          const at = ids.indexOf(id)
          if (at >= 0) position = at + 1
          else if (!sharedOnly || (M.has(id) && T.has(id))) ids.splice(position++, 0, id)
        }
      }
      // 先按首选方定位双方共有的新增 ID，再将各自独有的规则插到最近的保留前项之后。
      // 同一位置后插的排在前面，因此最后插首选方独有的规则。
      insert(preferred.rules, true)
      insert(other.rules)
      insert(preferred.rules)
      return ids
    }
    const value = (key: 'enabled' | 'onError') => {
      const field = fields.find(item => item.key === key)!
      return field.conflict ? (choices[key] === 'mine' ? mine[key] : theirs[key]) : field.value
    }
    const mineIds = arrange(mine, theirs), theirsIds = arrange(theirs, mine)
    // 两份预览共用已选定的规则内容，写回草稿时再复制。
    const preview = (ids: string[]) => ({ enabled: value('enabled') as boolean, onError: value('onError') as CodexPrivacyPolicy['onError'], rules: ids.map(id => result.get(id)!) })
    return { mine: preview(mineIds), theirs: preview(theirsIds), orderConflict: !sameConfig(mineIds, theirsIds) }
  }
  return { conflicts, resolve }
}

export function mergePolicyForSave(base: CodexPrivacyPolicy, mine: CodexPrivacyPolicy, theirs: CodexPrivacyPolicy) {
  const merge = mergePolicy(base, mine, theirs)
  if (merge.conflicts.length) return
  const { mine: merged, orderConflict } = merge.resolve({})
  if (orderConflict) return

  // 全局开关、失败处理和规则顺序都会影响其他规则。两侧不一致时，只接受执行内容完整来自一侧的结果。
  // 规则名不参与执行，另一侧仅改名不影响判断；同一 ID 的内容冲突已在上面按整条规则拦截。
  const order = (policy: CodexPrivacyPolicy) => policy.rules.map(rule => rule.id)
  if (mine.enabled !== theirs.enabled || mine.onError !== theirs.onError || !sameConfig(order(mine), order(theirs))) {
    const execution = (policy: CodexPrivacyPolicy) => ({
      enabled: policy.enabled, onError: policy.onError,
      rules: policy.rules.map(({ id, enabled, steps }) => ({ id, enabled, steps })),
    })
    const result = execution(merged)
    if (!sameConfig(result, execution(mine)) && !sameConfig(result, execution(theirs))) return
  }
  return merged
}
