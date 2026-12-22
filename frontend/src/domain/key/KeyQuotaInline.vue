<script setup lang="ts">
import { computed } from 'vue'
import { keyBudgetWindows } from './budgetWindows'
import { UPopover, UProgress, UUnlimited } from '@/ui'
import type { KeyBudget } from '@/api/modules/keys'
import { formatUsd, t } from '@/i18n'

const props = defineProps<{ keyItem: KeyBudget }>()
const items = computed(() => keyBudgetWindows(props.keyItem))
const limitText = (limit: string) => formatUsd(limit, /[1-9]/.test(limit.split('.')[1] ?? '') ? undefined : 0)
</script>
<template>
  <div class="kq-wrap"><UPopover>
    <template #trigger>
      <div class="kq">
        <div v-for="item in items" :key="item.label" class="kq__w">
          <span class="kq__l">{{ item.shortLabel }}</span>
          <div class="kq__body">
            <span class="kq__v mono">
              <b>{{ formatUsd(item.used) }}</b><template v-if="item.percent !== null"><span class="faint">/</span>{{ limitText(item.limit) }}</template>
            </span>
            <!-- 列表信息密集，不限额只显示金额，留等高占位不画斜纹 -->
            <UProgress v-if="item.percent !== null" class="kq__bar" :value="item.percent" auto />
            <span v-else class="kq__bar" />
          </div>
        </div>
      </div>
    </template>
    <ul class="kq__tip">
      <li v-for="item in items" :key="item.label">
        <b>{{ item.label }}</b><span class="mono">{{ t('common.v937683da32') }} {{ formatUsd(item.used, 'exact') }}<template v-if="item.percent !== null"> · {{ item.percent }}%</template></span>
        <span class="faint mono"><template v-if="item.percent !== null">{{ t('console.key.v8e7ddbeee3') }} {{ formatUsd(item.limit, 'exact') }} {{ t('console.key.v8d43c77514') }} {{ formatUsd(item.remaining, 'exact') }}</template><template v-else>{{ t('console.key.v8e7ddbeee3') }} <UUnlimited :size="14" /></template></span>
        <span class="faint">{{ item.timing }}</span>
      </li>
    </ul>
  </UPopover></div>
</template>
<style scoped>
/* 悬停触发器默认按内容收缩，撑满单元格后进度条才能用上剩余宽度 */
.kq-wrap { width: 100%; }
.kq-wrap :deep(.u-pop-trigger) { display: flex; width: 100%; }
/* 每格用 display: contents 共享父级的「标签 | 金额」两列 × 两格，两行的标签与金额上下对齐；
   无限额时不显示「/ ∞」，明细在悬停浮层里 */
.kq { display: grid; grid-template-columns: max-content minmax(0, 1fr) max-content minmax(0, 1fr); align-items: start; gap: 6px 8px; width: 100%; font-size: var(--text-xs); padding: 8px 0; }
.kq__w { display: contents; }
.kq__l { color: var(--text-3); white-space: nowrap; }
/* 进度条画在金额下方；无限额时保留等高占位，各行高度一致 */
.kq__body { display: grid; gap: 3px; min-width: 0; }
.kq__v { display: inline-flex; align-items: baseline; white-space: nowrap; color: var(--text-2); }
.kq__v b { color: var(--text); font-weight: 600; }
.kq__bar, .kq__bar :deep(.u-prog) { display: block; height: 3px; }

.kq__tip { margin: 0; padding: 0; list-style: none; display: grid; gap: 8px; }
.kq__tip li { display: grid; gap: 2px; }
</style>
