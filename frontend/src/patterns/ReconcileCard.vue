<script setup lang="ts">
import { TriangleAlert } from '@lucide/vue'
import { UCard } from '@/ui'
import { t } from '@/i18n'
import { fmtUpdated } from '@/utils/format'

/**
 * 页面级配置（系统设置、备份设置、隐私设置）的冲突核对卡片：警示色左边框 + 标题前警示图标，
 * 冲突说明作为卡片描述（不再另放提示框），最新版本的更新时间放在标题右侧；正文放 ReconcilePanel 与冲突块。
 */
defineProps<{ title: string, description?: string, updatedAt?: string | null }>()
</script>

<template>
  <UCard class="rcc">
    <template #header>
      <div class="rcc__titles">
        <h3><TriangleAlert :size="16" class="rcc__icon" />{{ title }}</h3>
        <p v-if="description">{{ description }}</p>
      </div>
    </template>
    <template v-if="updatedAt" #actions><span class="rcc__time">{{ t('console.reconcile.updatedAt', { time: fmtUpdated(updatedAt) }) }}</span></template>
    <slot />
  </UCard>
</template>

<style scoped>
.rcc { border-left: 3px solid var(--warn); }
.rcc__titles { min-width: 0; }
.rcc__titles h3 { display: flex; align-items: center; gap: 6px; font-size: var(--fs-title); font-weight: var(--fw-title); line-height: 1.35; }
.rcc__icon { flex: none; color: var(--warn); }
.rcc__titles p { margin-top: 4px; font-size: var(--fs-desc); font-weight: 500; color: var(--text-2); }
.rcc__time { color: var(--text-2); font-size: var(--text-xs); white-space: nowrap; }
</style>
