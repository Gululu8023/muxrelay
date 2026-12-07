<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USelect, USwitch } from '@/ui'
import { ApiError } from '@/api/request'
import { createAccountGroup, getAccountGroup, updateAccountGroup } from '@/api/modules/groups'
import type { AccountGroup, AccountGroupRef, AccountModelAccess, FastMode } from '@/api/modules/groups'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = withDefaults(defineProps<{ open: boolean, group: AccountGroup | null, neighbors?: AccountGroupRef[] }>(), { neighbors: () => [] })
const emit = defineEmits<{ close: [], saved: [] }>()
const toast = useToast()
const COLORS = ['#64748B', '#2563EB', '#0D9488', '#7C5CFC', '#D97706', '#DB2777', '#DC2626']
const name = ref(''), description = ref(''), color = ref(COLORS[1]!), alpha = ref('FF')
const customColorInput = ref<HTMLInputElement | null>(null)
const fastMode = ref<FastMode>('default'), allowImage = ref(true), allowSubagents = ref(true)
const access = ref<AccountModelAccess['mode']>('all'), models = ref('')
const error = ref(''), saving = ref(false), conflict = ref(false), unknown = ref(false)
const expectedUpdatedAt = ref(''), latest = ref<AccountGroup | null>(null), checking = ref(false)
let generation = 0
function fill(group: AccountGroup | null) {
  name.value = group?.name ?? ''; description.value = group?.description ?? ''
  color.value = group?.color.slice(0, 7) ?? COLORS[1]!; alpha.value = group?.color.slice(7, 9) || 'FF'
  fastMode.value = group?.fastMode ?? 'default'; allowImage.value = group?.allowImageGeneration ?? true
  allowSubagents.value = group?.allowSubagents ?? true
  access.value = group?.modelAccess.mode ?? 'all'; models.value = group?.modelAccess.models.join(', ') ?? ''
  expectedUpdatedAt.value = group?.updatedAt ?? ''
}
watch(() => props.open, open => {
  generation++
  if (!open) return
  fill(props.group); error.value = ''; conflict.value = false; unknown.value = false; latest.value = null
}, { immediate: true })
const fastOptions = computed(() => ['default', 'enabled', 'disabled'].map(value => ({ value, label: t('console.group.fast.' + value) })))
const accessOptions = computed(() => ['all', 'allowlist', 'denylist'].map(value => ({ value, label: t('console.group.access.' + value) })))
function close() { if (!saving.value) emit('close') }
async function checkLatest() {
  if (!props.group || checking.value) return
  const current = generation
  checking.value = true
  try {
    const record = await getAccountGroup(props.group.id, { silent: true })
    if (current === generation) latest.value = record
  }
  catch (cause) { if (current === generation) error.value = operationError(cause) }
  finally { checking.value = false }
}
function acceptLatest() {
  if (!latest.value) return
  // 用户核对最新字段后，才允许保留草稿并采用新版本；不在 409 后自动重试。
  expectedUpdatedAt.value = latest.value.updatedAt
  conflict.value = false; unknown.value = false; latest.value = null; error.value = ''
}
function replaceDraft() {
  if (!latest.value) return
  fill(latest.value)
  conflict.value = false; unknown.value = false; latest.value = null; error.value = ''
}
async function save() {
  if (saving.value || conflict.value || unknown.value) return
  const list = [...new Set(models.value.split(/[,，\s]+/).filter(Boolean))]
  const invalidModel = list.some(model => model.includes('*') || new TextEncoder().encode(model).length > 256)
  if (!name.value.trim() || [...name.value.trim()].length > 100) { error.value = t('console.group.nameRequired'); return }
  if (access.value !== 'all' && (!list.length || list.length > 256 || invalidModel)) { error.value = t('console.group.modelsRequired'); return }
  saving.value = true; error.value = ''
  try {
    const draft = {
      name: name.value.trim(), description: description.value.trim() || null, color: color.value + alpha.value,
      fastMode: fastMode.value, allowImageGeneration: allowImage.value, allowSubagents: allowSubagents.value,
      modelAccess: { mode: access.value, models: access.value === 'all' ? [] : list },
    }
    if (props.group) await updateAccountGroup({ ...draft, id: props.group.id, expectedUpdatedAt: expectedUpdatedAt.value }, { silent: true })
    else await createAccountGroup(draft, { silent: true })
    toast.push(t('console.saved'), 'success'); emit('saved'); emit('close')
  }
  catch (cause) {
    error.value = operationError(cause)
    conflict.value = cause instanceof ApiError && cause.status === 409
    unknown.value = !(cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
  }
  finally { saving.value = false }
}

const isCustom = computed(() => !COLORS.includes(color.value.toUpperCase()))
const nearGroup = computed(() => {
  const rgb = (hex:string) => [1,3,5].map(offset => parseInt(hex.slice(offset,offset+2),16))
  const selected = rgb(color.value)
  // 颜色提示只使用页面已读取的分组，不为一条辅助提示加载完整目录。
  return props.neighbors.find(group => group.id !== props.group?.id && rgb(group.color).reduce((sum,value,index) => sum + (value-selected[index]!) ** 2,0) < 45 ** 2)
})
</script>
<template>
  <UDialog :open="open" :title="group ? t('console.group.vc9a709e092', { value0: group.name }) : t('console.group.create')" size="md" @close="close">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UNotice v-if="unknown" tone="warn">{{ t('console.unknownResult') }}</UNotice>
    <div v-if="(conflict || unknown) && group" class="gf__reconcile">
      <UButton :loading="checking" @click="checkLatest">{{ t('console.group.checkLatest') }}</UButton>
      <div v-if="latest" class="gf__latest">
        <b>{{ t('console.group.latest') }}</b>
        <dl>
          <div><dt>{{ t('console.group.name') }}</dt><dd>{{ latest.name }}</dd></div>
          <div><dt>{{ t('console.group.description') }}</dt><dd>{{ latest.description || '—' }}</dd></div>
          <div><dt>{{ t('console.group.color') }}</dt><dd>{{ latest.color }}</dd></div>
          <div><dt>{{ t('console.group.policy') }}</dt><dd>{{ t('console.group.fast.' + latest.fastMode) }} · {{ t('console.group.image') }}: {{ t(latest.allowImageGeneration ? 'console.enabled' : 'console.disabled') }} · {{ t('console.group.subagents') }}: {{ t(latest.allowSubagents ? 'console.enabled' : 'console.disabled') }}</dd></div>
          <div><dt>{{ t('console.group.models') }}</dt><dd>{{ t('console.group.access.' + latest.modelAccess.mode) }} {{ latest.modelAccess.models.join(', ') }}</dd></div>
        </dl>
        <UButton @click="replaceDraft">{{ t('console.group.useLatest') }}</UButton>
        <UButton @click="acceptLatest">{{ t('console.group.keepDraft') }}</UButton>
      </div>
    </div>
    <UNotice v-else-if="unknown" tone="warn">{{ t('console.group.createUnknown') }}</UNotice>
    <div class="gf__body" :inert="saving || conflict || unknown">
      <UFormSection :title="t('console.key.basic')">
        <UFormGrid>
          <UField :label="t('console.guard.ruleFields.name')" required :error="error && !name.trim() ? error : undefined" :hint="group ? t('console.group.vb09fa287ac') : undefined"><UInput v-model="name" :disabled="!!group" :placeholder="t('console.group.vd53be4999e')" :aria-label="t('console.group.vd7e266bdc8')" /></UField>
          <UField :label="t('console.group.color')" :hint="t('console.group.v117dc60994')" :warning="nearGroup ? t('console.group.v59bb393334', { value0: nearGroup.name }) : undefined">
            <div class="gf__colors">
              <button v-for="c in COLORS" :key="c" type="button" :style="{ background: c }" :aria-label="c" :aria-pressed="color.toUpperCase() === c" @click="color = c" />
              <button type="button" class="gf__custom" :class="{ 'is-on': isCustom }" :title="t('console.group.customColor')" :aria-label="t('console.group.customColor')" :aria-pressed="isCustom" @click="customColorInput?.click()" />
              <input ref="customColorInput" v-model="color" class="gf__color-input" type="color" tabindex="-1" aria-hidden="true">
            </div>
            <div v-if="isCustom" class="gf__color-preview"><span class="gf__color-swatch" :style="{ background: color + alpha }" aria-hidden="true" /><span class="mono">{{ (color + alpha).toUpperCase() }}</span></div>
          </UField>
          <UField :label="t('console.guard.ruleFields.summary')" span><UInput v-model="description" :placeholder="t('console.group.vffae63408f')" :aria-label="t('console.group.va8283e1168')" /></UField>
        </UFormGrid>
      </UFormSection>

      <UFormSection :title="t('console.group.policy')" :note="t('console.group.policyHint')">
        <UFormGrid>
          <UField :label="t('console.group.fastLabel')"><USelect v-model="fastMode" :options="fastOptions" :aria-label="t('console.group.fastLabel')" /></UField>
          <UField :label="t('console.group.modelAccess')"><USelect v-model="access" :options="accessOptions" :aria-label="t('console.group.vc06323cd15')" /></UField>
          <UField :label="t('console.group.vad6f190968')" :hint="t('console.group.v46dd05a0ae')"><USwitch v-model="allowImage" :label="t('console.group.vad6f190968')" /></UField>
          <UField :label="t('console.group.vdfee6f98d7')" :hint="t('console.group.vf05604993b')"><USwitch v-model="allowSubagents" :label="t('console.group.vdfee6f98d7')" /></UField>
          <UField :label="t('console.group.models')" span :error="error && name.trim() && access !== 'all' ? error : undefined" :hint="t('console.group.v8beab2368d')"><UInput v-model="models" :disabled="access === 'all'" placeholder="gpt-5-codex, gpt-5-mini" :aria-label="t('console.group.models')" mono /></UField>
        </UFormGrid>
      </UFormSection>
    </div>
    <template #footer>
      <UButton @click="close">{{ t('console.cancel') }}</UButton>
      <UButton variant="primary" :loading="saving" :disabled="conflict || unknown" @click="save">{{ t('console.save') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动 */
.gf__body { max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
.gf__colors { position: relative; display: flex; gap: 8px; height: var(--control-h); align-items: center; }
.gf__colors button { width: 22px; height: 22px; border: 2px solid var(--surface); border-radius: 6px; box-shadow: 0 0 0 1px var(--line-strong); cursor: pointer; }
.gf__colors button[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--text-2); }
.gf__custom { position: relative; width: 22px; height: 22px; border: 2px solid var(--surface); border-radius: 6px; box-shadow: 0 0 0 1px var(--line-strong); cursor: pointer;
  background: conic-gradient(#ef4444, #f59e0b, #22c55e, #06b6d4, #6366f1, #d946ef, #ef4444); }
.gf__custom.is-on { box-shadow: 0 0 0 2px var(--text-2); }
/* 彩虹入口保持可辨认，当前色单独预览；色块和色值均保留保存时的透明度。 */
.gf__color-preview { display: flex; align-items: center; gap: 8px; margin-top: var(--space-2); font-size: var(--text-xs); color: var(--text-2); }
.gf__color-swatch { width: 22px; height: 22px; flex: none; border: 1px solid var(--line-strong); border-radius: 6px; }
.gf__color-input { position: absolute; width: 1px; height: 1px; padding: 0; border: 0; opacity: 0; pointer-events: none; }
</style>
