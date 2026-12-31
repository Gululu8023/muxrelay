<script setup lang="ts">
import { Undo2 } from '@lucide/vue'
import { UBadge, UCard, UIconButton } from '@/ui'
import { t } from '@/i18n'

/**
 * 设置卡片：每张卡片必须有标题；有未保存修改时标题旁出现「已修改」并可单卡撤销。
 * codexOnly 表示只对 Codex（OpenAI）生效。id 用于「定位到下一项」滚动。
 */
defineProps<{ id: string, title: string, description?: string, changed?: boolean, codexOnly?: boolean, flush?: boolean }>()
const emit = defineEmits<{ undo: [] }>()
</script>

<template>
  <div :id="`setting-${id}`" class="sc">
    <UCard :title="title" :description="description" :flush="flush">
      <template v-if="$slots.status" #status><slot name="status" /></template>
      <template #actions>
        <UBadge v-if="codexOnly" tone="neutral">{{ t('console.settings.codexOnly') }}</UBadge>
        <slot name="actions" />
        <template v-if="changed">
          <UBadge tone="warn" dot>{{ t('console.settings.modified') }}</UBadge>
          <UIconButton :label="t('console.settings.undoCard')" size="sm" @click="emit('undo')"><Undo2 :size="14" /></UIconButton>
        </template>
      </template>
      <slot />
    </UCard>
  </div>
</template>

<style scoped>
.sc { scroll-margin-top: var(--space-4); }
.sc.is-flash :deep(.u-card) { border-color: var(--accent); }
</style>
