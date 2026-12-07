import { ref, watch } from 'vue'

/** 全局平台范围：顶栏切换，各页共用并持久化。 */
export type Scope = 'all' | 'openai' | 'anthropic'

const KEY = 'muxrelay-console-scope'
const scope = ref<Scope>((localStorage.getItem(KEY) as Scope | null) ?? 'all')
watch(scope, v => localStorage.setItem(KEY, v))

export function useScope() {
  const matches = (provider: string) => scope.value === 'all' || scope.value === provider
  return { scope, matches }
}
