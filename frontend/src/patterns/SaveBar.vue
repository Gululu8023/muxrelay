<script setup lang="ts">
import { ArrowDown, Save, Undo2 } from '@lucide/vue'
import { UButton } from '@/ui'
import { t } from '@/i18n'

/**
 * 未保存提示条：配置页共用的唯一保存入口，有修改时从底部浮出。
 * show 与 count 分开：尚未通过校验的输入可能不计入有修改的卡片数，此时仍要能撤销；定位、撤销和保存的具体行为由页面决定。
 * 页面需预留底部内边距，避免遮住最后一张卡片。
 */
defineProps<{ show: boolean, count: number, saving?: boolean, saveDisabled?: boolean, undoDisabled?: boolean }>()
const emit = defineEmits<{ locate: [], undo: [], save: [] }>()
</script>

<template>
  <Transition name="savebar">
    <div v-if="show" class="sbar" role="region" :aria-label="t('console.settings.changed')">
      <span class="sbar__dot" /><b class="num">{{ count }}</b> {{ t('console.settings.unsavedCards') }}
      <button type="button" class="sbar__locate" @click="emit('locate')"><ArrowDown :size="13" />{{ t('console.settings.locate') }}</button>
      <div class="sbar__actions">
        <UButton variant="ghost" :disabled="saving || undoDisabled" @click="emit('undo')"><template #icon><Undo2 :size="14" /></template>{{ t('console.settings.undoAll') }}</UButton>
        <UButton variant="primary" :loading="saving" :disabled="saveDisabled" @click="emit('save')"><template #icon><Save :size="14" /></template>{{ t('console.save') }}</UButton>
      </div>
    </div>
  </Transition>
</template>

<style scoped>
.sbar {
  position: fixed; left: calc(50% + var(--sidebar-w) / 2); bottom: var(--space-5); transform: translateX(-50%); z-index: var(--z-sticky); display: flex; align-items: center; gap: var(--space-3);
  padding: var(--space-2) var(--space-2) var(--space-2) var(--space-4); background: var(--surface); border: 1px solid var(--line-strong);
  border-radius: var(--radius-pill); box-shadow: var(--shadow-2);
}
.sbar__dot { width: 8px; height: 8px; border-radius: 50%; background: var(--warn-solid); }
.sbar__locate { display: inline-flex; align-items: center; gap: 4px; border: 0; background: none; color: var(--accent-text); font-weight: 550; cursor: pointer; }
.sbar__actions { display: flex; gap: var(--space-2); margin-left: var(--space-3); }
.savebar-enter-active, .savebar-leave-active { transition: transform var(--dur) var(--ease), opacity var(--dur) var(--ease); }
.savebar-enter-from, .savebar-leave-to { transform: translate(-50%, 16px); opacity: 0; }
</style>
