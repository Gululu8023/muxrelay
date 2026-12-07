<script setup lang="ts" generic="V extends string">
import { UTabs } from '@/ui'

/**
 * 页面分区标签：所有带多个分区的页面（内容审查、隐私脱敏、系统设置）统一使用，
 * 位于页面头部下方；右侧 slot 放该页面级的搜索或操作。
 */
defineProps<{ items: { value: V, label: string, count?: number }[] }>()
const model = defineModel<V>({ required: true })
</script>

<template>
  <div class="pt">
    <UTabs v-model="model" :items="items" />
    <div v-if="$slots.default" class="pt__right"><slot /></div>
  </div>
</template>

<style scoped>
.pt { display: flex; align-items: center; gap: var(--space-4); border-bottom: 1px solid var(--line); }
.pt__right { margin-left: auto; display: flex; align-items: center; gap: var(--space-2); padding-bottom: 4px; }
</style>
