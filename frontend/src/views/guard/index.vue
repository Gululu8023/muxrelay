<script setup lang="ts">
import { CircleHelp, Settings2 } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { UButton, UDialog, UNotice } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import GuardConfigDialog from '@/domain/guard/GuardConfigDialog.vue'
import GuardGuide from '@/domain/guard/GuardGuide.vue'
import GuardOverview from '@/domain/guard/GuardOverview.vue'
import GuardEvents from '@/domain/guard/GuardEvents.vue'
import GuardRecords from '@/domain/guard/GuardRecords.vue'
import GuardRuleManagement from '@/domain/guard/GuardRuleManagement.vue'
import { createGuardState, getPendingDrafts, guardListKey } from '@/domain/guard/state'
import PageHeader from '@/layout/PageHeader.vue'
import PageTabs from '@/patterns/PageTabs.vue'
import { t } from '@/i18n'
import { useRemoteData } from '@/composables/useRemoteData'
import { getGuardRecordPage } from '@/api/modules/guard'
const route = useRoute(), router = useRouter(), { data: settings, error, refresh, refreshRange, query } = createGuardState()
const tabs = ['overview', 'events', 'records', 'rules'] as const
type Tab = (typeof tabs)[number]
const tab = computed<Tab>({ get: () => tabs.includes(route.query.tab as Tab) ? route.query.tab as Tab : 'overview', set: value => { void router.replace({ query: { tab: value } }) } })
// 保留旧入口：画像归概览、当前限制归事件处置的限制筛选、候选归规则，说明通过页头弹窗打开。
watch(() => route.query, value => {
  if (value.tab === 'profiles') void router.replace({ query: { ...value, tab: value.view === 'locks' ? 'events' : 'overview', view: undefined, restriction: value.view === 'locks' ? 'active' : undefined } })
  else if (value.tab === 'events' && value.view === 'restrictions') void router.replace({ query: { ...value, view: undefined, restriction: 'active' } })
  else if (value.tab === 'learning') void router.replace({ query: { ...value, tab: 'rules', view: 'candidates' } })
  else if (value.tab === 'guide') void router.replace({ query: { ...value, tab: 'overview', help: '1' } })
  else if (value.tab === 'records' && value.processingStatus) void router.replace({ query: { ...value, tab: 'events' } })
}, { immediate: true })
watch(tab, refreshRange, { flush: 'sync' })
const help = computed({ get: () => route.query.help === '1', set: value => { void router.replace({ query: { ...route.query, help: value ? '1' : undefined } }) } })
const config = ref(false), cfgGroup = ref<'local' | 'review' | 'lock' | 'learning'>('local')
function openConfig(value: 'local' | 'review' | 'lock' | 'learning' = 'local') { if (help.value) help.value = false; cfgGroup.value = value; config.value = true }
function navigate(value: 'overview' | 'events' | 'records' | 'rules' | 'learning' | 'profiles') {
  void router.replace({ query: { tab: value === 'learning' ? 'rules' : value === 'profiles' ? 'overview' : value, view: value === 'learning' ? 'candidates' : undefined } })
}
// 与规则管理卡片同一口径：只计已形成规则草稿的待审核候选。
const { data: pending } = useRemoteData(signal => getPendingDrafts(query.value.protocol, { signal, silent: true }), { cache: 'guard.pendingDrafts', key: () => query.value.protocol })
// 人工待办只统计原始事件，涵盖完整保留期；后续受限请求不重复占用徽标。
const { data: triage } = useRemoteData(signal => getGuardRecordPage({ ...query.value, page: 1, pageSize: 1, eventsOnly: true, processingStatus: 'pending' }, { signal, silent: true }), { cache: 'guard.triage', key: () => query.value.protocol })
// 计数徽标只提示待办，为 0 时隐藏。
const tabCount = (value: Tab) => (value === 'rules' ? pending.value?.length : value === 'events' ? triage.value?.total : undefined) || undefined
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.guard.title')" :description="t('console.guard.description')"><template #actions><UButton @click="help = true"><template #icon><CircleHelp :size="14" /></template>{{ t('console.guard.tabs.guide') }}</UButton></template></PageHeader>
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <PageTabs v-model="tab" :items="tabs.map(value => ({ value, label: t('console.guard.tabs.' + value), count: tabCount(value) }))">
      <StatusText v-if="settings" :tone="!settings.config.enabled ? 'danger' : settings.config.mode === 'observe' ? 'warn' : 'ok'">{{ settings.config.enabled ? t('console.guard.mode.' + settings.config.mode) : t('console.disabled') }}</StatusText>
      <UButton @click="openConfig()"><template #icon><Settings2 :size="14" /></template>{{ t('console.guard.config') }}</UButton>
    </PageTabs>
    <div class="gd__body" :class="{ 'is-scroll': tab === 'overview' }">
      <GuardOverview v-if="tab === 'overview'" @config="openConfig" />
      <GuardEvents v-else-if="tab === 'events'" />
      <GuardRecords v-else-if="tab === 'records'" :key="guardListKey(route.query)" />
      <GuardRuleManagement v-else />
    </div>
    <UDialog :open="help" :title="t('console.guard.tabs.guide')" size="doc" @close="help = false"><div class="gd__guide"><GuardGuide @config="openConfig" @navigate="navigate" /></div></UDialog>
    <GuardConfigDialog :open="config" :group="cfgGroup" @close="config = false" @saved="refresh" />
  </div>
</template>
<style scoped>
.gd__body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.gd__body.is-scroll { display: block; overflow: auto; }
.gd__guide { height: 65vh; display: flex; min-height: 0; }
</style>
