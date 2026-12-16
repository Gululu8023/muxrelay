<script setup lang="ts">
import { ArrowDown, Save, Undo2 } from '@lucide/vue'
import { computed, nextTick, ref, watch } from 'vue'
import { onBeforeRouteLeave, useRoute } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import { UButton, UNotice } from '@/ui'
import RuntimeSection from '@/domain/settings/RuntimeSection.vue'
import UpstreamSection from '@/domain/settings/UpstreamSection.vue'
import PageHeader from '@/layout/PageHeader.vue'
import PageTabs from '@/patterns/PageTabs.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ReconcileCard from '@/patterns/ReconcileCard.vue'
import ConfigPublicationStatus from '@/domain/shared/ConfigPublicationStatus.vue'
import { CARD_FIELDS, CARD_SECTION, createSystemSettings } from '@/composables/useSystemSettings'
import type { SettingSection } from '@/composables/useSystemSettings'
import { t } from '@/i18n'
const state = createSystemSettings()
const { draft, latest, loading, saving, blocked, issue, error, openEditors, changed, changedCards, sectionCount, save, reset, load, reconcile } = state
// 对比表回传：已没有待取舍的差异（修改已生效或与最新值相同）时只给一个完成按钮
const resolved = ref(false)
const section = ref<SettingSection>('runtime'), jump = ref(0), route = useRoute()
watch(() => route.query.tab, value => { if (value === 'runtime' || value === 'upstream') section.value = value }, { immediate: true })
const visited = ref(new Set<SettingSection>([section.value]))
watch(section, value => visited.value.add(value), { immediate: true })
watch(section, () => { state.readonlyRevision.value++ })
const tabs = computed(() => (['runtime', 'upstream'] as const).map(value => ({ value, label: t('console.settings.' + value), count: sectionCount(value) || undefined })))
async function locateNext() {
  const card = changedCards.value[jump.value++ % changedCards.value.length]
  if (!card) return
  section.value = CARD_SECTION[card]; await nextTick()
  document.getElementById('setting-' + card)?.scrollIntoView({ behavior: 'smooth', block: 'center' })
}
const { confirm } = useConfirm()
onBeforeRouteLeave(async () => !saving.value && ((!changed.value && !openEditors.value) || await confirm(t('console.settings.unsaved'))))
</script>
<template>
  <div class="page-flow">
    <div class="set">
      <PageHeader :title="t('console.settings.title')" :description="t('console.settings.description')" />
      <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
      <ConfigPublicationStatus :revision="state.saved.value?.configRevision" />
      <UButton v-if="!draft" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
      <ReconcileCard v-if="blocked" :title="t(issue === 'unknown' ? 'console.reconcile.unknownTitle' : 'console.reconcile.title')" :description="resolved ? undefined : t(issue === 'unknown' ? 'console.reconcile.unknownNotice' : 'console.reconcile.conflictNotice')" :updated-at="latest?.updatedAt">
        <ReconcilePanel :loading="loading" :error="error" @retry="load(true)">
          <template v-if="latest">
            <ConfigComparison v-model:resolved="resolved" keep-hint kind="settings" :baseline="state.original.value" :before="state.pending.value" :after="state.current.value" :fields="Object.values(CARD_FIELDS).flat()" :atomic-fields="state.atomicFields" caption="" />
            <p v-if="!resolved && state.identityConflict.value" class="faint st__hint">{{ t('console.settings.reconcileProfileHint') }}</p>
            <div class="st__decide">
              <UButton v-if="resolved" variant="primary" :disabled="openEditors > 0" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton>
              <template v-else><UButton :disabled="openEditors > 0" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="openEditors > 0" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template>
            </div>
          </template>
        </ReconcilePanel>
      </ReconcileCard>
      <template v-if="draft">
        <PageTabs v-model="section" :items="tabs" />
        <fieldset :disabled="saving || loading || blocked" class="set__fields">
          <RuntimeSection v-if="visited.has('runtime')" v-show="section === 'runtime'" />
          <UpstreamSection v-if="visited.has('upstream')" v-show="section === 'upstream'" />
        </fieldset>
      </template>
    </div>
    <Transition name="savebar">
      <div v-if="changed" class="set__bar" role="region" :aria-label="t('console.settings.changed')">
        <span class="set__bar-dot" /><b class="num">{{ changedCards.length }}</b> {{ t('console.settings.unsavedCards') }}
        <button type="button" class="set__locate" @click="locateNext"><ArrowDown :size="13" />{{ t('console.settings.locate') }}</button>
        <div class="set__bar-actions">
          <UButton variant="ghost" :disabled="saving || blocked || openEditors > 0" @click="reset"><template #icon><Undo2 :size="14" /></template>{{ t('console.settings.undoAll') }}</UButton>
          <UButton variant="primary" :loading="saving" :disabled="blocked || loading || openEditors > 0" @click="save()"><template #icon><Save :size="14" /></template>{{ t('console.save') }}</UButton>
        </div>
      </div>
    </Transition>
  </div>
</template>
<style scoped>
/* 设置页不是弹窗，冲突核对收进独立卡片：版本号在卡片标题右侧，说明与取舍按钮同一行，按钮靠右 */
.st__decide { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: var(--space-2); }
.st__hint { margin: 0; font-size: var(--text-xs); }
.page-flow { padding-bottom: 96px; }
/* 配置页与其他页面共用全站容器；卡片全宽纵向堆叠，两列对齐由卡内的设置行网格负责 */
.set { width: 100%; display: grid; gap: var(--space-4); align-content: start; }
.set__bar {
  position: fixed; left: calc(50% + var(--sidebar-w) / 2); bottom: var(--space-5); transform: translateX(-50%); z-index: var(--z-sticky); display: flex; align-items: center; gap: var(--space-3);
  padding: var(--space-2) var(--space-2) var(--space-2) var(--space-4); background: var(--surface); border: 1px solid var(--line-strong);
  border-radius: var(--radius-pill); box-shadow: var(--shadow-2);
}
.set__bar-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--warn-solid); }
.set__locate { display: inline-flex; align-items: center; gap: 4px; border: 0; background: none; color: var(--accent-text); font-weight: 550; cursor: pointer; }
.set__bar-actions { display: flex; gap: var(--space-2); margin-left: var(--space-3); }
.savebar-enter-active, .savebar-leave-active { transition: transform var(--dur) var(--ease), opacity var(--dur) var(--ease); }
.savebar-enter-from, .savebar-leave-to { transform: translate(-50%, 16px); opacity: 0; }
.set__fields { border: 0; margin: 0; padding: 0; min-width: 0; display: grid; gap: var(--space-4); }
</style>
