import { computed, ref, watch } from 'vue'
import { getAccountGroupOptions } from '@/api/modules/groups'
import { getProxyOptions } from '@/api/modules/proxies'
import { useRemoteData } from '@/composables/useRemoteData'
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'

/** 目录每次最多读取 50 项；完整选择保留在表单，不用分页结果覆盖已选 ID。 */
export function useAccountOptions(kind: 'groups' | 'proxies', active: () => boolean, enabledOnly?: () => boolean) {
  const page = ref(1), search = ref('')
  const { query, submit } = useDebouncedSearch(search)
  watch(query, () => { page.value = 1 }, { flush: 'sync' })
  const remote = useRemoteData(signal => {
    if (!active()) return Promise.resolve(null)
    const params = { page: page.value, pageSize: 50, search: query.value.trim() || undefined }, options = { signal, silent: true }
    if (kind === 'groups') return getAccountGroupOptions(params, options)
    // 新账号授权和导入需要已启用的代理，由服务端先筛选再分页。已有账号可绑定停用代理。
    return getProxyOptions(enabledOnly?.() ? { ...params, enabled: true } : params, options)
  })
  watch(remote.data, value => { if (value) page.value = Math.min(page.value, Math.max(1, value.page.totalPages)) })
  return { ...remote, items: computed(() => remote.data.value?.items ?? []), page, search, submitSearch: submit,
    total: computed(() => remote.data.value?.page.total ?? 0), totalPages: computed(() => Math.max(1, remote.data.value?.page.totalPages ?? 1)) }
}
