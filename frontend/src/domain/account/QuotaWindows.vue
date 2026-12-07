<script setup lang="ts">
import { UProgress, UValue } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { fmtPercent } from '@/utils/format'
import { formatDate, t } from '@/i18n'
defineProps<{ account: Pick<Account, 'authenticationKind' | 'quota'>, compact?: boolean }>()
</script>
<template>
  <div v-if="account.authenticationKind === 'api_key' && !account.quota.windows.length" class="qw qw--none faint">{{ t('console.quotaCell.noWindow') }}</div>
  <div v-else-if="!account.quota.windows.length" class="qw qw--none faint">{{ t('console.account.v51e6239ac1') }}</div>
  <div v-else class="qw" :class="{ 'is-compact': compact }">
    <div v-for="w in account.quota.windows" :key="w.key" class="qw__row">
      <span class="qw__label">{{ w.limitName || w.labelDisplay }}</span>
      <UProgress :value="w.usedPercent" auto />
      <span class="qw__pct mono"><UValue :value="w.usedPercent" :format="v => fmtPercent(v, 0)" :unknown-hint="t('console.account.v4831e8f6c6')" /></span>
      <span v-if="!compact" class="qw__reset faint">{{ w.resetAt ? formatDate(w.resetAt) : t('console.unknown') }}</span>
    </div>
  </div>
</template>
<style scoped>
.qw { display: grid; gap: 6px; }
.qw--none { font-size: var(--text-sm); }
.qw__row { display: grid; grid-template-columns: 44px 1fr 38px; align-items: center; gap: 8px; font-size: var(--text-xs); }
.qw:not(.is-compact) .qw__row { grid-template-columns: 52px 1fr 38px 120px; font-size: var(--text-sm); }
.qw__label { color: var(--text-2); }
.qw__pct { text-align: right; }
.qw__reset { text-align: right; font-size: var(--text-xs); white-space: nowrap; }
</style>
