<script setup lang="ts">
import { UButton, UNotice } from '@/ui'
import { t } from '@/i18n'
import { fmtUpdated } from '@/utils/format'

/**
 * 冲突核对视图的正文：发生冲突或结果未知时由宿主自动读取最新版本，这里只呈现读取状态与差异。
 * 单项编辑弹窗在冲突时用它替换表单，取舍按钮放在弹窗底栏；批量弹窗在每个冲突项下以 compact 形式展示。
 *  - notice：冲突说明，整个视图只出现一次（宿主不再另显冲突错误）。
 *  - loading / error：读取中与读取失败；失败时提供重新读取，读取成功前宿主不应允许做出取舍。
 *  - updatedAt / renamedTo：最新版本的更新时间（短格式，靠右放在差异上方）；名称变化时单独以警示色提示。
 *    批量列表把更新时间放在条目标题行，不传 updatedAt。
 *  - check 插槽：无法自动读取时（如新建结果未知需按名称查找）放置查找入口。
 */
defineProps<{ notice?: string, loading?: boolean, error?: string, updatedAt?: string | null, renamedTo?: string, compact?: boolean }>()
const emit = defineEmits<{ retry: [] }>()
</script>

<template>
  <section class="rp" :class="{ 'is-compact': compact }" aria-live="polite">
    <UNotice v-if="notice" tone="warn">{{ notice }}</UNotice>
    <slot name="check" />
    <p v-if="loading" class="rp__meta">{{ t('console.reconcile.reading') }}</p>
    <div v-else-if="error" class="rp__error"><span>{{ error }}</span><UButton size="sm" @click="emit('retry')">{{ t('console.reconcile.retry') }}</UButton></div>
    <template v-else>
      <p v-if="renamedTo" class="rp__renamed">{{ t('console.reconcile.renamed', { name: renamedTo }) }}</p>
      <p v-if="updatedAt" class="rp__meta rp__time">{{ t('console.reconcile.updatedAt', { time: fmtUpdated(updatedAt) }) }}</p>
      <slot />
    </template>
  </section>
</template>

<style scoped>
.rp { display: grid; gap: var(--space-3); }
.rp.is-compact { gap: var(--space-2); }
.rp__meta { margin: 0; color: var(--text-2); font-size: var(--text-xs); }
/* 更新时间靠右并贴近下方差异的表头，不单独占据视觉焦点 */
.rp__time { text-align: right; margin-bottom: calc(var(--space-3) * -1); }
.rp.is-compact .rp__time { margin-bottom: calc(var(--space-2) * -1); }
.rp__renamed { margin: 0; color: var(--warn); font-size: var(--text-xs); font-weight: 600; }
.rp__error { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-2); color: var(--danger); font-size: var(--text-xs); }
/* 对比表自带上下外边距，面板内由网格间距统一控制 */
.rp :deep(.cc) { margin: 0; }
</style>
