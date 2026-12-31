<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UDialog, UInput, USegmented } from '@/ui'
import { useSystemSettings } from '@/composables/useSystemSettings'
import { t } from '@/i18n'
import { BookOpen, Copy, ExternalLink } from '@lucide/vue'
import { useToast } from '@/composables/useToast'
import { copyToClipboard } from '@/utils/clipboard'
import PlatformColumns from '@/patterns/PlatformColumns.vue'
import SettingCard from '@/patterns/SettingCard.vue'
import SettingGrid from '@/patterns/SettingGrid.vue'
import SettingRow from '@/patterns/SettingRow.vue'
const { draft: d, isCardChanged: ch, resetCard, invalidSections } = useSystemSettings()
// MiB 只作为输入单位；读取任意字节上限时保留小数，不截断已有配置。
const bodyLimit = computed({
  get: () => Number.isFinite(d.value.responsesMaxDecompressedBodyBytes) ? String(d.value.responsesMaxDecompressedBodyBytes / 1048576) : '',
  set: (value: string) => { d.value.responsesMaxDecompressedBodyBytes = value.trim() ? Number(value) * 1048576 : NaN },
})
const semver = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$/
const err = (value: string | null) => value && (!semver.test(value) || value.length > 64) ? t('console.settings.versionInvalid') : ''
const errors = computed(() => ({ d: err(d.value.minCodexDesktopVersion), c: err(d.value.minCodexCliVersion), a: err(d.value.minClaudeCodeVersion) }))
watch([() => d.value.responsesMaxDecompressedBodyBytes, errors], ([value, errors]) => { invalidSections.value.admission = !Number.isSafeInteger(value) || value <= 0 || !!(errors.d || errors.c || errors.a) }, { immediate: true })
const toast = useToast(), help = ref(false), helpTab = ref<'desktop' | 'cli'>('desktop')
// 原型示例中的包名与安装地址不作为发布合同；桌面端指向官方下载，CLI 使用已公开的包管理器入口。
const COMMANDS = computed(() => ({ desktop: [{ label: t('console.settings.officialDownload'), cmd: 'https://chatgpt.com/codex' }], cli: [
  { label: 'npm', cmd: 'npm install -g @openai/codex' },
  { label: 'Homebrew', cmd: 'brew install --cask codex' },
] }))
async function copy(value: string) {
  if (await copyToClipboard(value)) toast.push(t('console.copied'), 'success')
  else toast.push(t('console.copyFailed'), 'danger')
}
function official() { window.open('https://chatgpt.com/codex', '_blank', 'noopener,noreferrer') }
</script>
<template>
  <SettingCard id="admission" :title="t('console.settings.cards.admission')" :description="t('console.settings.admissionHint')" flush :changed="ch('admission')" @undo="resetCard('admission')">
    <SettingGrid>
      <SettingRow id="bl" :label="t('console.settings.v28e97b6166')" :description="t('console.settings.bodyLimitHint')">
        <UInput v-model="bodyLimit" type="number" align="end" unit="MiB" :aria-label="t('console.settings.v28e97b6166')" mono />
      </SettingRow>
    </SettingGrid>
    <p class="ac__cap"><b>{{ t('console.settings.vf76a2087c9') }}</b>{{ t('console.settings.minimumVersionHint') }}</p>
    <PlatformColumns>
      <template #openai-actions><UButton size="sm" variant="ghost" @click="help = true"><template #icon><BookOpen :size="14" /></template>{{ t('console.settings.v74902bcda6') }}</UButton></template>
      <template #openai>
        <SettingRow id="v-d" :label="t('console.settings.fields.minCodexDesktopVersion')" :description="errors.d || undefined"><UInput :model-value="d.minCodexDesktopVersion ?? ''" @update:model-value="value => d.minCodexDesktopVersion = value || null" align="end" unlimited-hint :aria-label="t('console.settings.fields.minCodexDesktopVersion')" mono /></SettingRow>
        <SettingRow id="v-c" :label="t('console.settings.fields.minCodexCliVersion')" :description="errors.c || undefined"><UInput :model-value="d.minCodexCliVersion ?? ''" @update:model-value="value => d.minCodexCliVersion = value || null" align="end" unlimited-hint :aria-label="t('console.settings.fields.minCodexCliVersion')" mono /></SettingRow>
      </template>
      <template #anthropic>
        <SettingRow id="v-a" :label="t('console.settings.fields.minClaudeCodeVersion')" :description="errors.a || undefined"><UInput :model-value="d.minClaudeCodeVersion ?? ''" @update:model-value="value => d.minClaudeCodeVersion = value || null" align="end" unlimited-hint :aria-label="t('console.settings.fields.minClaudeCodeVersion')" mono /></SettingRow>
      </template>
    </PlatformColumns>

    <UDialog :open="help" :title="t('console.settings.vd3ec9ad962')" size="md" @close="help = false">
      <USegmented v-model="helpTab" :aria-label="t('console.key.client')" :options="[{ label: 'Codex Desktop', value: 'desktop' }, { label: 'Codex CLI', value: 'cli' }]" />
      <ul class="ac__cmds">
        <li v-for="c in COMMANDS[helpTab]" :key="c.cmd">
          <span>{{ c.label }}</span>
          <code class="mono">{{ c.cmd }}</code>
          <UButton size="sm" variant="ghost" :aria-label="t('console.settings.veefc62701f', { value0: c.label })" @click="copy(c.cmd)"><template #icon><Copy :size="14" /></template></UButton>
        </li>
      </ul>
      <UButton v-if="helpTab === 'desktop'" size="sm" @click="official"><template #icon><ExternalLink :size="14" /></template>{{ t('console.settings.vdd4e43a30e') }}</UButton>
      <template #footer><UButton variant="primary" @click="help = false">{{ t('console.close') }}</UButton></template>
    </UDialog>
  </SettingCard>
</template>

<style scoped>
.ac__cap { display: flex; gap: var(--space-3); align-items: baseline; margin: 0; padding: var(--space-3) var(--pad-card) var(--space-2); border-top: 1px solid var(--line); color: var(--text-3); font-size: var(--fs-hint); }
.ac__cap b { color: var(--text); font-size: var(--text-sm); font-weight: 550; }
.ac__cmds { margin: var(--space-3) 0; padding: 0; list-style: none; display: grid; gap: var(--space-2); }
.ac__cmds li { display: grid; grid-template-columns: 170px 1fr auto; align-items: center; gap: var(--space-3); font-size: var(--text-sm); }
.ac__cmds code { padding: 6px 8px; border-radius: var(--radius-sm); background: var(--surface-2); font-size: var(--text-xs); word-break: break-all; }
</style>
