<script setup lang="ts">
import { Settings2 } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { UButton, UNotice } from '@/ui'
import StatusText from '@/domain/shared/StatusText.vue'
import GuardConfigDialog from '@/domain/guard/GuardConfigDialog.vue'
import GuardGuide from '@/domain/guard/GuardGuide.vue'
import GuardLearning from '@/domain/guard/GuardLearning.vue'
import GuardOverview from '@/domain/guard/GuardOverview.vue'
import GuardProfiles from '@/domain/guard/GuardProfiles.vue'
import GuardRecords from '@/domain/guard/GuardRecords.vue'
import GuardRules from '@/domain/guard/GuardRules.vue'
import { createGuardState } from '@/domain/guard/state'
import PageHeader from '@/layout/PageHeader.vue'
import PageTabs from '@/patterns/PageTabs.vue'
import { t } from '@/i18n'
import { useRemoteData } from '@/composables/useRemoteData'
import { getGuardCandidates } from '@/api/modules/guard'
const route = useRoute(), router = useRouter(), { data: settings, error, refresh, refreshRange, query } = createGuardState()
const tabs = ['overview', 'records', 'profiles', 'rules', 'learning', 'guide'] as const
type Tab = (typeof tabs)[number]
const tab = computed<Tab>({ get: () => tabs.includes(route.query.tab as Tab) ? route.query.tab as Tab : 'overview', set: value => { void router.replace({ query: { tab: value } }) } })
watch(tab, refreshRange, { flush: 'sync' })
const config = ref(false), cfgGroup = ref<'local' | 'review' | 'lock' | 'learning'>('local')
function openConfig(value: 'local' | 'review' | 'lock' | 'learning' = 'local') { cfgGroup.value = value; config.value = true }
const { data: pending } = useRemoteData(signal => getGuardCandidates({ page: 1, pageSize: 1, status: 'pending', protocol: query.value.protocol }, { signal, silent: true }), { cache: 'guard.pending', key: () => query.value.protocol })
</script>
<template>
  <div class="page-fill">
    <PageHeader :title="t('console.guard.title')" :description="t('console.guard.description')" />
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <PageTabs v-model="tab" :items="tabs.map(value => ({ value, label: t('console.guard.tabs.' + value), count: value === 'learning' ? pending?.total : undefined }))">
      <StatusText v-if="settings" :tone="!settings.config.enabled ? 'danger' : settings.config.mode === 'observe' ? 'warn' : 'ok'">{{ settings.config.enabled ? t('console.guard.mode.' + settings.config.mode) : t('console.disabled') }}</StatusText>
      <UButton @click="openConfig()"><template #icon><Settings2 :size="14" /></template>{{ t('console.guard.config') }}</UButton>
    </PageTabs>
    <div class="gd__body" :class="{ 'is-scroll': tab === 'overview' }">
      <GuardOverview v-if="tab === 'overview'" @config="openConfig" />
      <GuardRecords v-else-if="tab === 'records'" />
      <GuardProfiles v-else-if="tab === 'profiles'" />
      <GuardRules v-else-if="tab === 'rules'" />
      <GuardLearning v-else-if="tab === 'learning'" />
      <GuardGuide v-else @config="openConfig" @navigate="value => (tab = value)" />
    </div>
    <GuardConfigDialog :open="config" :group="cfgGroup" @close="config = false" @saved="refresh" />
  </div>
</template>
<style scoped>
.gd__body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.gd__body.is-scroll { display: block; overflow: auto; }
</style>
