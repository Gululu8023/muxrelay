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
  <UPopover>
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
  </UPopover>
</template>
<style scoped>
.kq { display: grid; gap: 6px; width: 100%; font-size: var(--text-xs); padding: 8px 0; }
.kq__w { display: grid; grid-template-columns: 14px 104px minmax(36px, 1fr); align-items: center; gap: 8px; }
.kq__l { color: var(--text-3); }
.kq__v { display: inline-flex; align-items: center; white-space: nowrap; color: var(--text-2); }
.kq__v b { color: var(--text); font-weight: 600; }
.kq__bar :deep(.u-prog), .kq__bar { height: 4px; }

.kq__tip { margin: 0; padding: 0; list-style: none; display: grid; gap: 8px; }
.kq__tip li { display: grid; gap: 2px; }
</style>
