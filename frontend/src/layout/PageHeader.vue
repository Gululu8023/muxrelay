<script setup lang="ts">
import { LayoutGrid } from '@lucide/vue'
import { computed } from 'vue'
import { t } from '@/i18n'
import { useRoute } from 'vue-router'
import { USegmented } from '@/ui'
import { useScope } from '@/composables/useScope'
import type { Scope } from '@/composables/useScope'
import TimeRangePicker from './TimeRangePicker.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'

/**
 * 页面头部：每个页面第一行，全站统一。
 *   标题  [平台范围]                         [时间范围] [页面级操作]
 *   一句话说明
 * 平台范围紧挨标题；是否显示由路由 meta.scoped / meta.ranged 决定。
 * 说明是给用户看的一句话：这个页面能做什么，短句、不写实现细节和口径（口径放 descriptionHint 悬停或页内）。
 */
defineProps<{ title: string, description?: string, descriptionHint?: string }>()
const route = useRoute()
const { scope } = useScope()

const scopeOptions = computed<{ label: string, value: Scope }[]>(() => [
  { label: t('console.allProviders'), value: 'all' },
  { label: 'OpenAI', value: 'openai' },
  { label: 'Anthropic', value: 'anthropic' },
])
const scoped = computed(() => route.meta.scoped === true)
const ranged = computed(() => route.meta.ranged === true)
</script>

<template>
  <header class="ph">
    <div class="ph__row">
      <h1>{{ title }}</h1>
      <USegmented v-if="scoped" v-model="scope" :options="scopeOptions" :aria-label="t('console.providerScope')">
        <template #icon="{ option }"><LayoutGrid v-if="option.value === 'all'" :size="14" /><ProviderMark v-else :provider="option.value" :label="false" :size="14" bare /></template>
      </USegmented>
      <div class="ph__sp" />
      <TimeRangePicker v-if="ranged" />
      <slot name="actions" />
    </div>
    <p v-if="description" :title="descriptionHint">{{ description }}</p>
  </header>
</template>

<style scoped>
.ph { flex: none; }
.ph__row { display: flex; align-items: center; gap: var(--space-4); min-height: 44px; }
/* 中文标题不收紧字距；与平台切换额外留 8px，避免控件贴着标题抢视线 */
h1 { margin-right: var(--space-2); font-size: var(--text-page); font-weight: 800; line-height: 1.15; }
.ph__sp { flex: 1; }
/* 说明用半粗体与标题成组阅读，字号小于卡片标题，避免层级颠倒 */
p { margin-top: 10px; color: var(--text-2); font-size: var(--text-lg); font-weight: 600; line-height: 1.3; }
</style>
