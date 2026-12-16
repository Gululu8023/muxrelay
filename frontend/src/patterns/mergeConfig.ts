export function configObject(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

export function sameConfig(left: unknown, right: unknown): boolean {
  if (Object.is(left, right)) return true
  if (Array.isArray(left) && Array.isArray(right))
    return left.length === right.length && left.every((value, i) => sameConfig(value, right[i]))
  if (!configObject(left) || !configObject(right)) return false
  const keys = Object.keys(left)
  return keys.length === Object.keys(right).length
    && keys.every(key => Object.hasOwn(right, key) && sameConfig(left[key], right[key]))
}

// 只合并普通配置数据。列表是一项完整选择，不能按索引拼接；映射按键合并，区分删除和显式 null。
// 返回独立草稿，后续编辑不能改变下一轮核对的基线。
export function mergeConfig<T>(baseline: T, draft: T, latest: T, atomicFields?: readonly string[]): T {
  function copy(value: unknown): unknown {
    if (Array.isArray(value)) return value.map(copy)
    if (!configObject(value)) return value
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, copy(item)]))
  }
  function merge(base: unknown, mine: unknown, remote: unknown, path: string): unknown {
    if (sameConfig(base, mine)) return copy(remote)
    // 与 ConfigComparison 使用相同的字段路径，整组取舍的对象不再继续合并子字段。
    if (atomicFields?.includes(path)) return copy(mine)
    if (!configObject(mine) || !configObject(remote) || !(base == null || configObject(base))) return copy(mine)
    const original = base ?? {}
    const entries: [string, unknown][] = []
    for (const key of new Set([...Object.keys(mine), ...Object.keys(remote)])) {
      if (!Object.hasOwn(mine, key)) {
        if (!Object.hasOwn(original, key)) entries.push([key, copy(remote[key])])
      } else if (!Object.hasOwn(remote, key)) {
        if (!Object.hasOwn(original, key) || !sameConfig(original[key], mine[key])) entries.push([key, copy(mine[key])])
      } else {
        entries.push([key, merge(Object.hasOwn(original, key) ? original[key] : undefined, mine[key], remote[key], path ? path + '.' + key : key)])
      }
    }
    return Object.fromEntries(entries)
  }
  return merge(baseline, draft, latest, '') as T
}
