<script setup lang="ts">
import { UProgress, UValue } from '@/ui'
import type { Account } from '@/api/modules/accounts'
import { fmtPercent } from '@/utils/format'
import { formatDate, t } from '@/i18n'
import { quotaWindowCode, quotaWindowLabel } from './quotaWindowLabel'
defineProps<{ account: Pick<Account, 'authenticationKind' | 'quota'>, compact?: boolean }>()
</script>
<template>
  <div v-if="account.authenticationKind === 'api_key' && !account.quota.windows.length" class="qw qw--none faint">{{ t('console.quotaCell.noWindow') }}</div>
  <div v-else-if="!account.quota.windows.length" class="qw qw--none faint">{{ t('console.account.v51e6239ac1') }}</div>
  <div v-else class="qw" :class="{ 'is-compact': compact }">
    <div v-for="w in account.quota.windows" :key="w.key" class="qw__row">
      <!-- 短代码（蓝色浓底分类标签）代替周期名，标签列只放额度桶名（如 Sonnet），避免「5H 5小时额度」重复；
           完整名称放在短代码的 title/aria-label。时长未知时短代码无法表达周期，标签列回退为完整名称 -->
      <span class="qw__code mono tint-blue tint-strong" role="img" :title="quotaWindowLabel(w)" :aria-label="quotaWindowLabel(w)">{{ quotaWindowCode(w) }}</span>
      <span class="qw__label" :title="quotaWindowLabel(w)">{{ quotaWindowCode(w) === '—' ? quotaWindowLabel(w) : w.limitName ?? '' }}</span>
      <UProgress :value="w.usedPercent" auto />
      <span class="qw__pct mono"><UValue :value="w.usedPercent" :format="v => fmtPercent(v, 0)" :unknown-hint="t('console.account.v4831e8f6c6')" /></span>
      <span v-if="!compact" class="qw__reset faint mono">{{ w.resetAt ? formatDate(w.resetAt) : t('console.unknown') }}</span>
    </div>
  </div>
</template>
<style scoped>
/* 行用 display: contents 共享父级列：代码列定宽，标签列按最长窗口名自适应（设上限），各行进度条起点对齐；超长名称省略并悬停看全称 */
.qw { display: grid; grid-template-columns: 32px minmax(0, max-content) 1fr 38px; align-items: center; gap: 6px 8px; font-size: var(--text-xs); }
.qw:not(.is-compact) { grid-template-columns: 32px minmax(0, max-content) 1fr 38px 120px; font-size: var(--text-sm); }
.qw--none { display: block; font-size: var(--text-sm); }
.qw__row { display: contents; }
.qw__code { display: grid; place-items: center; height: 20px; border-radius: var(--radius-sm); background: var(--tint-bg); color: var(--tint-fg); font-size: 10px; font-weight: 700; letter-spacing: 0.04em; white-space: nowrap; }
.qw__label { max-width: 140px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text-2); }
.qw.is-compact .qw__label { max-width: 96px; }
.qw__pct { text-align: right; }
.qw__reset { text-align: right; font-size: var(--text-xs); white-space: nowrap; }
</style>
