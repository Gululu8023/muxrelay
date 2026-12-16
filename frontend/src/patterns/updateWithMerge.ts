import { ApiError } from '@/api/request'
import { mergeConfig, sameConfig } from './mergeConfig'

function mergeEdits<T>(baseline: T, draft: T, latest: T, atomicFields?: readonly string[]) {
  const merged = mergeConfig(baseline, draft, latest, atomicFields)
  // 分别优先保留两侧修改。结果不一致时，自动取舍会丢失一侧的字段、删除意图或整组选择。
  return sameConfig(merged, mergeConfig(baseline, latest, draft, atomicFields)) ? merged : undefined
}

// 只处理已有记录的首次版本过期。返回 false 时，宿主用本次回读的详情或错误进入人工核对。
export async function updateWithMerge<V, T>(options: {
  signal: AbortSignal
  current: V
  draft: T
  /** 点击保留只确认了眼前的版本。再次过期时重新核对，不得继续自动合并。 */
  confirmed?: boolean
  config: (version: V) => T
  atomicFields?: readonly string[]
  /** 有执行顺序的规则用自己的三方合并；返回 undefined 时必须由操作者取舍。 */
  merge?: (baseline: T, draft: T, latest: T) => T | undefined
  read: () => Promise<V | undefined>
  canMerge?: (merged: T, latest: T) => boolean
  rebase: (version: V, merged: T) => void
  update: (version: V, values: T) => Promise<unknown>
}) {
  const { signal, current, draft, config, atomicFields, read, canMerge, rebase, update } = options
  const baseline = config(current)
  try {
    await update(current, draft)
    return true
  } catch (cause) {
    if (signal.aborted || options.confirmed || !(cause instanceof ApiError && cause.status === 409 && cause.code === 40902)) throw cause
  }
  const version = await read()
  if (!version || signal.aborted) return false
  const latest = config(version)
  const merged = options.merge ? options.merge(baseline, draft, latest) : mergeEdits(baseline, draft, latest, atomicFields)
  if (merged === undefined || canMerge?.(merged, latest) === false) return false
  if (sameConfig(merged, latest)) return true
  // 先让表单采用实际重提的基线和草稿，第二次失败时只交给原有错误处理，不再重试。
  rebase(version, merged)
  await update(version, merged)
  return true
}
