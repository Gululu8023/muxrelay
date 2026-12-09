<script setup lang="ts">
import { CircleCheck, Clock, PowerOff, ShieldAlert } from '@lucide/vue'
import { computed } from 'vue'
import { UEmpty, UIconTile, UProgress, UValue } from '@/ui'
import type { Tone } from '@/ui'
import type { DashboardCapacityInfo, DashboardPoolSummary, DashboardPoolAccount, DashboardModelRank } from '@/api/modules/dashboard'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import { fmtCompact, fmtPercent } from '@/utils/format'
import { formatUsd, t } from '@/i18n'
import AccountPoolGrid from './AccountPoolGrid.vue'
const props = defineProps<{ pool?: DashboardPoolSummary, capacity?: DashboardCapacityInfo, strategy?: string, models: DashboardModelRank[], accounts: DashboardPoolAccount[], loading?: boolean }>()
// 四类互斥且相加等于账号总数，与账号管理页同一口径：受限包含限流冷却（短时自动恢复）与额度受限（上游耗尽或本地限额暂停），分项在卡内列出。
// 受限分项只在有受限账号时显示：全为 0 的“限流冷却 0 · 额度受限 0”没有信息量。
const limitedDetail = computed(() => {
  const pool = props.pool
  const quota = pool ? pool.quotaPaused + pool.quotaExhausted : 0
  return pool && pool.rateLimited + quota > 0 ? t('console.account.overview.limitedHint', { rate: pool.rateLimited, quota }) : null
})
const rows = computed(() => [
  { key:'normal', label:t('console.dashboard.poolStates.normal'), icon:CircleCheck, tone:'ok' as Tone, n:props.pool?.normal ?? null },
  { key:'limited', label:t('console.dashboard.poolStates.limited'), icon:Clock, tone:'warn' as Tone, n:props.pool ? props.pool.rateLimited + props.pool.quotaPaused + props.pool.quotaExhausted : null, detail:limitedDetail.value },
  { key:'error', label:t('console.dashboard.poolStates.error'), icon:ShieldAlert, tone:'danger' as Tone, n:props.pool?.error ?? null },
  { key:'disabled', label:t('console.dashboard.poolStates.disabled'), icon:PowerOff, tone:'neutral' as Tone, n:props.pool?.disabled ?? null },
])
const shown = computed(() => props.accounts)
const rate = computed(() => props.pool?.total ? props.pool.normal / props.pool.total * 100 : null)
// 接口占比为 0–1；图条和百分比文本沿用原型的 0–100。
const ranking = computed(() => props.models.slice(0,5).map(model => ({ model:model.model, provider:model.providers.length === 1 ? model.providers[0] : undefined, calls:model.requestCount, tokens:model.totalTokens, cost:model.estimatedCost, share:model.requestShare * 100 })))
const used = computed(() => props.capacity?.usedSlots ?? null), max = computed(() => props.capacity?.totalSlots ?? null), available = computed(() => props.capacity?.availableSlots ?? null)
const pct = computed(() => used.value !== null && max.value !== null && max.value > 0 ? used.value / max.value * 100 : null)
const load = computed(() => pct.value === null ? null : pct.value >= 90 ? 'danger' : pct.value >= 70 ? 'warn' : null)
const full = computed(() => pct.value !== null && pct.value >= 100)
</script>
<template>
  <section class="pc">
    <div class="pc__col">
      <header><div><h3>{{ t('console.dashboard.modelRanking') }}</h3><p>{{ t('console.dashboard.v79463267ac') }}</p></div></header>
      <UEmpty v-if="!ranking.length" :title="t('console.dashboard.vb407883fa1')" :hint="t('console.dashboard.vfa2ed4841e')" />
      <ol v-else class="pc__rank">
        <li v-for="(r, i) in ranking" :key="r.model">
          <span class="pc__no mono">{{ i + 1 }}</span>
          <ProviderMark :provider="r.provider ?? 'unknown'" :label="false" :size="22" />
          <div class="pc__mdl">
            <b class="mono" :title="r.model">{{ r.model }}</b>
            <span class="pc__share"><i :style="{ width: `${r.share}%` }" /></span>
          </div>
          <div class="pc__val"><b class="mono">{{ fmtCompact(r.calls) }}</b><small class="faint">{{ fmtPercent(r.share, 0) }}</small></div>
          <div class="pc__val"><b class="mono">{{ r.tokens == null ? '—' : fmtCompact(r.tokens) }}</b><small class="faint">Token</small></div>
          <div class="pc__val"><b class="mono" :title="formatUsd(r.cost, 'exact')"><UValue :value="r.cost === null ? null : formatUsd(r.cost)" :unknown-hint="t('console.dashboard.ve9d317d523')" /></b><small class="faint">{{ t('console.dashboard.tabs.cost') }}</small></div>
        </li>
      </ol>
    </div>

    <div class="pc__col">
      <header>
        <div><h3>{{ t('console.dashboard.ve9acff25b3') }}</h3><p>{{ t('console.dashboard.v75b4431f2b') }}</p></div>
        <div class="pc__rate"><b class="mono" :class="{ warn: (rate ?? 100) < 90 }"><UValue :value="rate" :format="v => fmtPercent(v, 1)" /></b><small>{{ t('console.dashboard.v442b15666c') }}</small></div>
      </header>
      <div class="pc__counts">
        <div v-for="r in rows" :key="r.key" :class="`is-${r.tone}`"><UIconTile :icon="r.icon" :tone="r.tone" size="sm" /><span class="pc__cl">{{ r.label }}<small v-if="r.detail" class="pc__cd" :title="r.detail">{{ r.detail }}</small></span><b class="mono"><UValue :value="r.n" /></b></div>
      </div>
      <AccountPoolGrid :accounts="shown" />
    </div>

    <div class="pc__col">
      <header><div><h3>{{ t('console.dashboard.capacity') }}</h3><p>{{ t('console.dashboard.v84d9e3ac76') }}</p></div></header>
      <div class="pc__panel">
        <!-- 标签在上、数字在下，与旁边三格同一阅读方向；不把标签推到最右形成中间空洞 -->
        <span class="pc__lbl">{{ t('console.dashboard.v8f0dc69c65') }}</span>
        <div class="pc__big"><b class="mono"><UValue :value="used" /></b><span class="faint mono"> / <UValue :value="max" /></span><span v-if="full" class="pc__full">{{ t('console.dashboard.vae7faf211c') }}</span><em class="mono" :class="load ? `is-${load}` : ''"><UValue :value="pct" :format="v => fmtPercent(v, 0)" /></em></div>
        <UProgress :value="pct" auto />
      </div>
      <div class="pc__panel pc__nums">
        <div><span>{{ t('console.settings.fields.maxConcurrentPerAccount') }}</span><b class="mono"><UValue :value="capacity?.maxConcurrentPerAccount" /></b></div>
        <div><span>{{ t('console.dashboard.v50e81b8f9b') }}</span><b class="mono"><UValue :value="max" /></b></div>
        <div><span>{{ t('console.dashboard.vabf261f655') }}</span><b class="mono" :class="load ? `is-${load}` : ''"><UValue :value="available" /></b></div>
      </div>
      <div class="pc__panel pc__strategy"><span>{{ t('console.settings.cards.rotation') }}</span><b>{{ strategy ? t('console.settings.strategy.' + strategy) : '—' }}</b></div>
    </div>
  </section>
</template>
<style scoped>
/* 外框：一张横向大卡，三栏用竖线分隔；三栏各自带标题，没有总标题 */
.pc { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(0, 1.1fr) minmax(0, 0.95fr); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-1); }
.pc__col { display: flex; flex-direction: column; gap: var(--space-3); min-width: 0; padding: var(--pad-card); }
.pc__col + .pc__col { border-left: 1px solid var(--line); }
.pc__col header { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--space-3); }
.pc__col h3 { margin: 0; font-size: var(--fs-title); font-weight: var(--fw-title); line-height: 1.35; }
.pc__col header p { margin: 2px 0 0; font-size: var(--fs-desc); color: var(--text-2); }
.pc__rate { display: grid; justify-items: end; line-height: 1.15; }
.pc__rate b { font-size: 20px; font-weight: 650; color: var(--ok); }
.pc__rate b.warn { color: var(--warn); }
.pc__rate small { font-size: var(--text-xs); color: var(--text-3); }
.pc__nums { display: grid; }
.pc__rank { margin: 0; padding: 0; list-style: none; display: grid; }
.pc__rank li { display: grid; grid-template-columns: 18px 22px minmax(0, 1fr) 64px 72px 72px; gap: var(--space-3); align-items: center; min-height: 48px; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.pc__rank li:last-child { border-bottom: 0; }
.pc__no { color: var(--text-3); font-size: var(--text-xs); text-align: center; }
.pc__mdl { display: grid; gap: 5px; min-width: 0; }
.pc__mdl b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pc__share { display: block; height: 4px; border-radius: 2px; background: var(--surface-2); overflow: hidden; }
.pc__share i { display: block; height: 100%; border-radius: 2px; background: var(--accent); }
.pc__val { display: grid; justify-items: end; line-height: 1.25; }
.pc__val b { font-weight: 600; }
.pc__val small { font-size: var(--text-xs); }

.pc__counts { display: grid; grid-template-columns: 1fr 1fr; gap: var(--space-2); }
/* 状态面板：用各自状态色的色块底（--stat-mix，浅 20% / 深 28%，按主题取值），图标与数字着状态色，一眼按颜色找到异常；
   不再用灰底（灰底会吃掉淡彩色），也不用写死比例（深色主题需要更高比例才看得出） */
.pc__counts > div { --c: var(--text-3); display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 10px; padding: 10px var(--space-3); border-radius: var(--radius-md); background: color-mix(in srgb, var(--c) var(--stat-mix), var(--surface)); border: 1px solid color-mix(in srgb, var(--c) var(--cmix-border), var(--surface)); }
.pc__counts > div.is-ok { --c: var(--ok-solid); }
.pc__counts > div.is-warn { --c: var(--warn-solid); }
.pc__counts > div.is-info { --c: var(--info-solid); }
.pc__counts > div.is-danger { --c: var(--danger-solid); }
/* 分项与标签同一行、单行省略，避免只有一张卡变高 */
.pc__cl { display: flex; align-items: baseline; gap: var(--space-2); min-width: 0; }
.pc__cd { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); color: var(--text-2); }
.pc__counts :deep(.u-tile) { background: var(--surface); }
.pc__cl { font-size: var(--text-sm); font-weight: 500; color: var(--text); }
.pc__counts > div > b { font-size: 20px; font-weight: 650; line-height: 1.1; color: color-mix(in oklab, var(--c) 85%, black); }

.pc__panel { padding: var(--space-3) var(--space-4); background: var(--surface-2); border-radius: var(--radius-md); display: grid; gap: 8px; }
.pc__big { display: flex; align-items: baseline; gap: 4px; }
.pc__big b { font-size: 26px; font-weight: 650; }
.pc__big em { margin-left: auto; font-style: normal; font-size: var(--text-sm); font-weight: 600; color: var(--text-2); }
.pc__big em.is-warn, .pc__nums b.is-warn { color: var(--warn); }
.pc__big em.is-danger, .pc__nums b.is-danger { color: var(--danger); }
.pc__full { margin-left: auto; padding: 1px 8px; border-radius: var(--radius-pill); background: var(--danger-soft); color: var(--danger); font-size: var(--text-xs); font-weight: 600; }
.pc__full + em { margin-left: 8px; }
.pc__lbl { font-size: var(--text-xs); color: var(--text-2); }
.pc__strategy b { font-size: var(--text-sm); font-weight: 600; color: var(--text); }
.pc__nums { grid-template-columns: repeat(3, 1fr); gap: var(--space-3); }
.pc__nums > div { display: grid; gap: 2px; }
.pc__nums > div > span, .pc__strategy > span { font-size: var(--text-xs); color: var(--text-2); }
.pc__nums b { font-size: 18px; }
.pc__strategy { display: flex; align-items: center; justify-content: space-between; }
@media (max-width: 1280px) { .pc { grid-template-columns: 1fr; } .pc__col + .pc__col { border-left: 0; border-top: 1px solid var(--line); } }
</style>
