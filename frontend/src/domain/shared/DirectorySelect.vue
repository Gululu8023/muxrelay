<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UInput, UNotice, USelect } from '@/ui'
import { getProxy } from '@/api/modules/proxies'
import { useRemoteData } from '@/composables/useRemoteData'
import { useAccountOptions } from '@/domain/account/useAccountOptions'
import { t } from '@/i18n'
const props = defineProps<{ kind: 'groups' | 'proxies', emptyValue: string, emptyLabel: string, label: string, disabled?: boolean, knownLabel?: string, enabledOnly?: boolean }>()
const selected = defineModel<string>({ required: true })
const active = ref(false), names = ref(new Map<string, { name: string, enabled: boolean }>())
const { items, page, search, submitSearch, total, totalPages, loading, error, refresh } = useAccountOptions(props.kind, () => active.value, () => !!props.enabledOnly)
// 与 GroupPicker 同一规则：选项超过一页才需要搜索；已有搜索词时保留输入框以便修改或清空
const searchable = computed(() => total.value > 50 || !!search.value)
watch(items, items => { for (const item of items) names.value.set(item.id, { name: item.name, enabled: item.enabled }) })
// 目录只在展开后分页读取；已绑定的代理即使停用或不在当前页，也按 ID 回填名称和状态。
const needsSelectedProxy = computed(() => props.kind === 'proxies' && !!selected.value && selected.value !== props.emptyValue && !props.knownLabel && !names.value.has(selected.value) && !items.value.some(item => item.id === selected.value))
const selectedProxy = useRemoteData(signal => getProxy(selected.value, { signal, silent: true }), { key: () => selected.value, enabled: () => needsSelectedProxy.value })
watch(selectedProxy.data, item => { if (item && !names.value.has(item.id)) names.value.set(item.id, { name: item.name, enabled: item.enabled }) })
const selectedError = computed(() => needsSelectedProxy.value ? selectedProxy.error.value : '')
const optionLabel = (item: { name: string, enabled: boolean }) => item.name + (item.enabled ? '' : ' · ' + t('console.disabled'))
const options = computed(() => [
  { value: props.emptyValue, label: props.emptyLabel },
  ...(selected.value !== props.emptyValue && !items.value.some(item => item.id === selected.value) ? [{ value: selected.value, label: names.value.has(selected.value) ? optionLabel(names.value.get(selected.value)!) : props.knownLabel ?? (needsSelectedProxy.value && !selectedError.value ? t('console.loading') : selected.value) }] : []),
  ...items.value.map(item => ({ value: item.id, label: optionLabel(item) })),
])
function opened() { if (active.value) refresh(); else active.value = true }
function retry() { if (error.value) refresh(); if (selectedError.value) selectedProxy.refresh() }
</script>
<template>
  <USelect v-model="selected" :options="options" :disabled="disabled" :aria-label="label" @opened="opened">
    <template v-if="searchable" #header><UInput v-model="search" :placeholder="t(kind === 'groups' ? 'console.directory.searchGroups' : 'console.directory.searchProxies')" :aria-label="label" clearable @keydown.enter="submitSearch" /></template>
    <template #footer><div class="ds__footer"><UNotice v-if="error || selectedError" tone="danger">{{ error || selectedError }} <UButton @click="retry">{{ t('console.retry') }}</UButton></UNotice><span v-else-if="loading || selectedProxy.loading.value" class="faint">{{ t('console.loading') }}</span><template v-if="totalPages > 1"><UButton :disabled="loading || page <= 1" :aria-label="t('console.directory.previous')" @click="page--">←</UButton><span>{{ page }} / {{ totalPages }}</span><UButton :disabled="loading || page >= totalPages" :aria-label="t('console.directory.next')" @click="page++">→</UButton></template></div></template>
  </USelect>
</template>
<style scoped>
.ds__footer { display: flex; align-items: center; justify-content: space-between; gap: var(--space-2); width: 100%; }
</style>
