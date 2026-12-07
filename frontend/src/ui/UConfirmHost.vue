<script setup lang="ts">
import UButton from './UButton.vue'
import UDialog from './UDialog.vue'
import { useConfirm } from '@/composables/useConfirm'
import { t } from '@/i18n'

/** 渲染 useConfirm() 发起的确认；在 App 根部挂载一次。 */
const { pending, settle } = useConfirm()
</script>

<template>
  <UDialog :open="!!pending" :title="pending?.title ?? t('console.confirm')" size="sm" top @close="settle(false)">
    <p class="u-confirm__msg">{{ pending?.message }}</p>
    <template #footer>
      <UButton @click="settle(false)">{{ t('console.cancel') }}</UButton>
      <UButton :variant="pending?.danger ? 'danger' : 'primary'" @click="settle(true)">{{ pending?.confirmText ?? t('console.confirm') }}</UButton>
    </template>
  </UDialog>
</template>

<style scoped>
.u-confirm__msg { margin: 0; color: var(--text); font-size: var(--text-md); line-height: 1.6; }
</style>
