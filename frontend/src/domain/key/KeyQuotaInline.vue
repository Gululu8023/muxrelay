<script setup lang="ts">
import { computed } from 'vue'
import { keyBudgetWindows } from './budgetWindows'
import { UPopover, UProgress, UUnlimited } from '@/ui'
import type { ApiKey } from '@/api/modules/keys'
import { formatDate, formatUsd, t } from '@/i18n'

const props = defineProps<{ keyItem: Pick<ApiKey, 'dailyUsedUsd' | 'dailyLimitUsd' | 'dailyResetsAt' | 'dailyWindowExplicit' | 'weeklyWindowExplicit' | 'weeklyUsedUsd' | 'weeklyLimitUsd' | 'weeklyResetsAt'> }>()
const items = computed(() => keyBudgetWindows(props.keyItem))
</script>
<template>
  <div class="kq-wrap"><UPopover>
    <template #trigger>
      <div class="kq">
        <div v-for="item in items" :key="item.label" class="kq__w">
          <span class="kq__l" :title="item.label">{{ item.shortLabel }}</span>
          <span class="kq__v mono"><b>{{ formatUsd(item.used) }}</b><span class="faint"> / </span><template v-if="item.percent !== null">{{ formatUsd(item.limit, /[1-9]/.test(item.limit.split('.')[1] ?? '') ? undefined : 0) }}</template><UUnlimited v-else :size="13" /></span>
          <UProgress v-if="item.percent !== null" class="kq__bar" :value="item.percent" auto /><span v-else />
        </div>
      </div>
    </template>
    <ul class="kq__tip"><li v-for="item in items" :key="item.label">
      <b>{{ item.label }}</b><span class="mono">{{ t('common.v937683da32') }} {{ formatUsd(item.used, 'exact') }}<template v-if="item.percent !== null"> · {{ item.percent }}%</template></span>
      <span class="faint mono"><template v-if="item.percent !== null">{{ t('console.key.v8e7ddbeee3') }} {{ formatUsd(item.limit, 'exact') }} {{ t('console.key.v8d43c77514') }} {{ formatUsd(item.remaining, 'exact') }}</template><template v-else>{{ t('console.key.v8e7ddbeee3') }} <UUnlimited :size="14" /></template></span>
      <span class="faint">{{ item.reset ? t(item.explicit ? 'console.key.quotaDetails.windowExpires' : 'console.key.resetsAt', { at: formatDate(item.reset) }) : t('console.key.windowNotOpened') }}</span>
    </li></ul>
  </UPopover></div>
</template>
<style scoped>
/* 悬停触发器默认按内容收缩，撑满单元格后进度条才能用上剩余宽度 */
.kq-wrap { width: 100%; }
.kq-wrap :deep(.u-pop-trigger) { display: flex; width: 100%; }
/* 行用 display: contents 共享父级列：标签（日 / 7 日）与金额按内容自适应并上下对齐，其余宽度全给进度条 */
.kq { display: grid; grid-template-columns: max-content max-content minmax(80px, 1fr); align-items: center; gap: 6px 8px; width: 100%; font-size: var(--text-xs); padding: 8px 0; }
.kq__w { display: contents; }
.kq__l { color: var(--text-3); }
.kq__v { display: inline-flex; align-items: center; white-space: nowrap; color: var(--text-2); }
.kq__v b { color: var(--text); font-weight: 600; }
.kq__bar :deep(.u-prog), .kq__bar { height: 4px; }

.kq__tip { margin: 0; padding: 0; list-style: none; display: grid; gap: 8px; }
.kq__tip li { display: grid; gap: 2px; }
</style>
