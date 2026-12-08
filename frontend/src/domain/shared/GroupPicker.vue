<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UCheckbox, UEmpty, UInput, UNotice } from '@/ui'
import type { AccountGroupRef } from '@/api/modules/groups'
import { useAccountOptions } from '@/domain/account/useAccountOptions'
import { t } from '@/i18n'
const props = withDefaults(defineProps<{ active: boolean, disabled?: boolean, variant?: 'cards' | 'compact' | 'list', known?: Array<Pick<AccountGroupRef, 'id' | 'name'> & Partial<AccountGroupRef>> }>(), { disabled: false, variant: 'cards', known: () => [] })
const selected = defineModel<string[]>({ required: true })
const ready = defineModel<boolean>('ready', { default: false })
const { data, pending, items, page, search, submitSearch, total, totalPages, loading, error, refresh } = useAccountOptions('groups', () => props.active)
watch([data, pending, error], () => { ready.value = !!data.value && !pending.value && !error.value }, { immediate: true })
const known = ref(new Map<string, Pick<AccountGroupRef, 'id' | 'name'> & Partial<AccountGroupRef>>())
watch([items, () => props.known], ([items, initial]) => { for (const item of [...initial, ...items]) known.value.set(item.id, item) }, { immediate: true })
// 翻页和搜索只替换候选目录；页外已选项仍可见、可取消，不静默缩小账号/密钥的授权范围。
const outside = computed(() => selected.value.filter(id => !items.value.some(item => item.id === id)).map(id => known.value.get(id) ?? { id, name: id }))
function toggle(id: string, checked: boolean) { selected.value = checked ? [...new Set([...selected.value, id])] : selected.value.filter(value => value !== id) }
</script>
<template>
  <div class="gpick" :class="`gpick--${variant}`">
    <UInput v-if="total > 50 || search" v-model="search" :disabled="disabled" :aria-label="t('console.directory.searchGroups')" :placeholder="t('console.directory.searchGroups')" clearable @keydown.enter="submitSearch" />
    <UNotice v-if="error" tone="danger">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <p v-if="loading" class="faint">{{ t('console.loading') }}</p>
    <div class="gpick__groups" :class="{ 'is-off': disabled }">
      <label v-for="group in [...outside, ...items]" :key="group.id" class="gpick__group" :class="{ 'is-on': selected.includes(group.id) }">
        <UCheckbox :disabled="disabled" :label="group.name" :model-value="selected.includes(group.id)" @update:model-value="checked => toggle(group.id, checked)" />
        <i v-if="variant !== 'list' && 'color' in group" class="gpick__sw" :style="{ '--g': group.color }" />{{ group.name }}<span v-if="group.enabled === false" class="faint">{{ t('console.disabled') }}</span>
      </label>
    </div>
    <!-- 未激活时不查询目录，空列表不代表「没有分组」，只在实际查询后显示空状态 -->
    <UEmpty v-if="active && !loading && !error && !items.length && !outside.length" :title="t('console.none')" />
    <div v-if="totalPages > 1" class="gpick__pages"><UButton :disabled="disabled || loading || page <= 1" :aria-label="t('console.directory.previous')" @click="page--">←</UButton><span class="faint">{{ page }} / {{ totalPages }}</span><UButton :disabled="disabled || loading || page >= totalPages" :aria-label="t('console.directory.next')" @click="page++">→</UButton></div>
  </div>
</template>
<style scoped>
.gpick { display: grid; gap: var(--space-2); }
.gpick__groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--space-2); }
.gpick__groups.is-off { opacity: 0.5; }
/* UCheckbox 的根节点也是 label，卡片样式只命中外层专用类，避免复选框多出边框和内边距。 */
.gpick__group { display: flex; align-items: center; gap: 8px; height: var(--control-h); padding: 0 var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); font-size: var(--text-sm); cursor: pointer; }
.gpick__group.is-on { border-color: var(--accent); background: var(--accent-soft); }
.gpick__groups.is-off .gpick__group { cursor: not-allowed; }
.gpick__sw { flex: none; width: 14px; height: 14px; border-radius: 4px; background: var(--g); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 8%); }
.gpick--compact .gpick__group { height: auto; min-width: 0; padding: 8px 10px; }
.gpick--compact .gpick__group:not(.is-on) { background: var(--surface-2); }
.gpick--list .gpick__groups { display: block; margin: var(--space-3) 0 0; }
.gpick--list .gpick__group { gap: 10px; height: auto; padding: 8px 4px; border: 0; border-bottom: 1px solid var(--line); border-radius: 0; background: transparent; font-size: inherit; }
.gpick__pages { display: flex; align-items: center; justify-content: flex-end; gap: var(--space-2); }
</style>
