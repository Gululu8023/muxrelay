import { onScopeDispose, ref } from 'vue'
import { getProxy } from '@/api/modules/proxies'

/**
 * 按代理 ID 取展示名称，供冲突对比等只持有 ID 的场景使用：首次查询时异步读取并缓存，
 * 读取完成前或读取失败时回退显示 ID，不向用户暴露内部标识以外的猜测值。
 */
export function useProxyNames() {
  const names = ref(new Map<string, string>())
  const requested = new Set<string>()
  const controller = new AbortController()
  onScopeDispose(() => controller.abort())
  function name(id: string) {
    if (!names.value.has(id) && !requested.has(id)) {
      requested.add(id)
      getProxy(id, { signal: controller.signal, silent: true })
        .then(proxy => { names.value = new Map(names.value).set(id, proxy.name) })
        // 读取失败保持显示 ID；不在渲染中反复重试
        .catch(() => undefined)
    }
    return names.value.get(id) ?? id
  }
  return { name }
}
