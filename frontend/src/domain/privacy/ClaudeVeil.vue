<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { computed, onScopeDispose, watch } from 'vue'
import { Copy, Info, Search, TriangleAlert } from '@lucide/vue'
import { UButton, UEmpty, UIconButton, UInput, UNotice, UPagination, UPopover, USelect, UTable, UValue } from '@/ui'
import EnumChip from '@/domain/shared/EnumChip.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import { useToast } from '@/composables/useToast'
import { copyToClipboard } from '@/utils/clipboard'
import type { TableColumn } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import PrivacyStatusBar from './PrivacyStatusBar.vue'
import ExpandColumns from '@/patterns/ExpandColumns.vue'
import ExpandSection from '@/patterns/ExpandSection.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import { getVeilRules, getVeilStatus, type VeilRule } from '@/api/modules/veil'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageState } from '@/composables/usePageCache'
import { t, formatNumber } from '@/i18n'
const props = withDefaults(defineProps<{ active?: boolean }>(), { active: true })
const page = usePageState('veil.page', 1), pageSize = usePageState('veil.size', 20), search = usePageState('veil.search', ''), enabled = usePageState('veil.enabled', 'all'), matcher = usePageState<'' | VeilRule['matcher']>('veil.matcher', '')
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
watch([pageSize, searchQuery, enabled, matcher], () => { page.value = 1 }, { flush: 'sync' })
const { data: health, pending: statusPending, error: statusError, refresh: refreshStatus } = useRemoteData(signal => getVeilStatus({ signal, silent: true, retry: false }), { cache: 'veil.status', key: () => 'status', enabled: () => props.active })
const { data: rules, loading, error: rulesError, refresh: refreshRules } = useRemoteData(signal => getVeilRules({ page: page.value, pageSize: pageSize.value, search: searchQuery.value.trim() || undefined, enabled: enabled.value === 'all' ? undefined : enabled.value === 'on', matcher: matcher.value || undefined }, { signal, silent: true }), { cache: 'veil.rules', key: () => JSON.stringify([page.value, pageSize.value, searchQuery.value, enabled.value, matcher.value]), enabled: () => props.active })
const error = computed(() => statusError.value || rulesError.value)
function refresh() { refreshStatus(); refreshRules() }
let statusTimer: ReturnType<typeof setTimeout> | undefined
function scheduleStatus() { clearTimeout(statusTimer); if (props.active && !document.hidden && !statusPending.value) statusTimer = setTimeout(refreshStatus, 60_000) }
watch([statusPending, () => props.active], scheduleStatus, { immediate: true })
function visible() { clearTimeout(statusTimer); if (props.active && !document.hidden) refreshStatus() }
document.addEventListener('visibilitychange', visible)
onScopeDispose(() => { clearTimeout(statusTimer); document.removeEventListener('visibilitychange', visible) })
watch(rules, value => { if (value) page.value = Math.min(page.value, Math.max(1, Math.ceil(value.total / pageSize.value))) })
const columns = computed<TableColumn[]>(() => [
  // 首列是序号性质的优先级：左对齐贴住表格左边线，数字列右对齐在被等比拉宽后会与工具栏错开
  { key: 'priority', label: t('console.privacy.priority'), width: '90px', kind: 'number', align: 'left' },
  { key: 'typePrefix', label: t('console.privacy.typePrefix'), width: '120px' },
  { key: 'id', label: t('console.privacy.ruleId'), width: '200px' },
  { key: 'matcher', label: t('console.privacy.matcher'), width: '110px' },
  { key: 'pattern', label: t('console.privacy.matchContent') },
  { key: 'enabled', label: t('console.privacy.state'), width: '90px' },
])
// 映射表达到上限的 80% 即提示：满额后新敏感值无法建立映射。
const mappingHigh = computed(() => { const v = health.value; return v?.mappingCount != null && v.maxMappings > 0 && v.mappingCount / v.maxMappings >= 0.8 })
/** 哈希、指纹等长值只显示首尾，复制与悬停仍是完整值，展开区行高不被撑高。 */
const short = (value: string) => value.length > 18 ? value.slice(0, 8) + '…' + value.slice(-6) : value

const h = computed(() => health.value ? { ...health.value, rules: rules.value } : undefined)
const MATCHER = computed(() => ({regex:t('console.privacy.matcherLabel.regex'),dictionary:t('console.privacy.matcherLabel.dictionary'),ip:t('console.privacy.matcherLabel.ip')}))
const filtering = computed(() => !!searchQuery.value.trim() || !!matcher.value)
const toast = useToast()
async function copy(value: string) {
  if (await copyToClipboard(value)) toast.push(t('console.copied'), 'success')
  else toast.push(t('console.copyFailed'), 'danger')
}
</script>
<template>
  <div class="cv">
    <UNotice v-if="error" tone="danger">{{ error }}<UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    <template v-if="h">
    <UNotice v-if="!h.ready" tone="danger" :title="t('console.privacy.v7596a8e992')">{{ h.lastError ?? t('console.privacy.vf6bfa88f4b') }}<p>{{ t('console.privacy.v298888841b') }}</p></UNotice>
    <!-- 状态条只放运行状态、映射用量与失败数；版本、指纹、累计次数等排查信息收进「运行详情」就地展开 -->
    <PrivacyStatusBar>
      <StatusText :tone="h.ready ? 'ok' : 'danger'">{{ h.ready ? t('console.privacy.ready') : t('console.privacy.notReady') }}</StatusText>
      <span class="ps-kv"><i>{{ t('console.privacy.mappings') }}</i><b class="mono" :class="{ 'is-warn': mappingHigh }">{{ h.mappingCount == null ? '—' : formatNumber(h.mappingCount) }} / {{ formatNumber(h.maxMappings) }}</b></span>
      <span class="ps-kv"><i>{{ t('console.privacy.failures') }}</i><b class="mono" :class="{ 'is-danger': h.failedOperations > 0 }">{{ formatNumber(h.failedOperations) }}</b></span>
      <template #actions>
        <UPopover>
          <template #trigger><span class="cv__notice"><TriangleAlert :size="14" />{{ t('console.privacy.va320d82b60') }}</span></template>
          <p class="cv__notice-body">{{ t('console.privacy.vbd1a029ccf') }}</p>
        </UPopover>
      </template>
      <template #details>
        <ExpandColumns>
        <ExpandSection :title="t('console.privacy.groupVersions')">
          <dl class="ps-dl">
            <dt>{{ t('console.privacy.gatewayRevision') }}</dt><dd><CopyText :text="h.revision" :label="short(h.revision)" :title="h.revision" /></dd>
            <dt>{{ t('console.guard.rulesVersion') }}</dt><dd><CopyText v-if="h.rulesRevision" :text="h.rulesRevision" :label="short(h.rulesRevision)" :title="h.rulesRevision" /><UValue v-else :value="null" :unknown-hint="t('console.privacy.vc96ec4f1e3')" /></dd>
          </dl>
        </ExpandSection>
        <ExpandSection :title="t('console.privacy.rules')">
          <dl class="ps-dl">
            <dt>{{ t('console.privacy.source') }}</dt><dd><EnumChip>{{ h.rules?.source === 'custom' ? t('console.privacy.v3f85cf4c2e') : t('console.privacy.v0f978cdfbb') }}</EnumChip></dd>
            <template v-if="h.packs"><dt>{{ t('console.privacy.packs') }}</dt><dd><EnumChip v-if="h.packs.secrets">{{ t('console.privacy.v56703024dd') }}</EnumChip><EnumChip v-if="h.packs.region">{{ t('console.privacy.region') }}</EnumChip></dd></template>
            <template v-if="h.rules?.allowlist.length"><dt>{{ t('console.privacy.allowlist') }}</dt><dd><EnumChip v-for="a in h.rules.allowlist" :key="a"><span class="mono">{{ a }}</span></EnumChip></dd></template>
          </dl>
        </ExpandSection>
        <ExpandSection :title="t('console.privacy.groupKeyStats')">
          <dl class="ps-dl">
            <dt>{{ t('console.privacy.fingerprint') }}<UPopover><template #trigger><Info :size="13" /></template><p class="cv__notice-body">{{ t('console.privacy.v6452fbd6e8') }}</p></UPopover></dt>
            <dd><CopyText v-if="h.keyFingerprint" :text="h.keyFingerprint" :label="short(h.keyFingerprint)" :title="h.keyFingerprint" /><span v-else class="faint">—</span></dd>
            <dt>{{ t('console.privacy.redactions') }}</dt><dd class="mono">{{ formatNumber(h.redactionOperations) }}</dd>
            <dt>{{ t('console.privacy.restorations') }}</dt><dd class="mono">{{ formatNumber(h.restorationOperations) }}</dd>
            <dt>{{ t('console.privacy.eviction') }}</dt><dd>{{ h.automaticEviction ? t('common.values.on') : t('console.close') }}</dd>
          </dl>
        </ExpandSection>
        </ExpandColumns>
      </template>
    </PrivacyStatusBar>
    </template>

    <ListPanel :title="t('console.privacy.vead3e3d5ec')" :count="rules?.total" :description="t('console.privacy.v3b5ec3533b')">
      <template #toolbar>
        <ListToolbar>
          <template #filters>
            <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.privacy.v3c58d0f240')" :aria-label="t('console.privacy.search')" clearable><template #icon><Search :size="14" /></template></UInput>
            <USelect v-model="matcher" :aria-label="t('console.privacy.matcher')" :options="[{ label: t('console.privacy.v57a59bf231'), value: '' }, { label: t('console.privacy.matcherLabel.regex'), value: 'regex' }, { label: t('console.privacy.matcherLabel.dictionary'), value: 'dictionary' }, { label: 'IP', value: 'ip' }]" />
          </template>
        </ListToolbar>
      </template>
      <UTable :columns="columns" :rows="rules?.items ?? []" :loading="loading" :interactive="false">
        <template #cell-id="{ row }"><span class="mono">{{ row.id }}</span></template>
        <template #cell-typePrefix="{ row }"><span class="mono">{{ row.typePrefix }}</span></template>
        <template #cell-matcher="{ row }"><EnumChip :label="MATCHER[row.matcher]" /></template>
        <template #cell-priority="{ row }"><span class="mono">{{ row.priority }}</span></template>
        <template #cell-pattern="{ row }">
          <span v-if="row.pattern" class="cv__pc"><span class="mono muted cv__pat">{{ row.pattern }}</span><UIconButton :label="t('console.privacy.vef7d4990f1')" size="sm" @click="copy(row.pattern)"><Copy :size="14" /></UIconButton></span>
          <span v-else-if="row.wordCount != null" class="muted">{{ row.wordCount }} {{ t('console.privacy.va10f8895f9') }}</span>
          <span v-else class="faint">{{ t('console.privacy.ipMatcher') }}</span>
        </template>
        <template #cell-enabled="{ row }"><StatusText :tone="row.enabled ? 'ok' : 'neutral'" :label="row.enabled ? t('console.guard.ruleFields.enabled') : t('console.dashboard.poolStates.disabled')" /></template>
        <template #empty><UEmpty v-if="filtering" :title="t('console.guard.noRules')" :hint="t('console.privacy.v9ec24bcb0f')" /><UEmpty v-else :title="t('console.privacy.v9d4839f688')" :hint="t('console.privacy.vb7bc7327fe')" /></template>
      </UTable>
      <template #footer>
        <UPagination v-model:page="page" v-model:page-size="pageSize" :total="rules?.total ?? 0" />
      </template>
    </ListPanel>
  </div>
</template>
<style scoped>
.cv { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--space-4); }
.cv__notice { display: inline-flex; align-items: center; gap: 6px; height: 26px; padding: 0 10px; border-radius: var(--radius-pill); background: var(--warn-soft); color: var(--warn); font-size: var(--text-xs); font-weight: 600; cursor: pointer; }
.cv__notice-body { margin: 0; max-width: 320px; font-size: var(--text-sm); line-height: 1.6; color: var(--text-2); }
.cv__pc { display: flex; align-items: center; gap: 6px; min-width: 0; }
.cv__pat { flex: 1; min-width: 0; white-space: nowrap; display: block; overflow: hidden; text-overflow: ellipsis; }
</style>
