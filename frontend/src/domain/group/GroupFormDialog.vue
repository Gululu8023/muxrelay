<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { UButton, UColorPicker, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USelect, USwitch } from '@/ui'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { updateWithMerge } from '@/patterns/updateWithMerge'
import { ApiError } from '@/api/request'
import { createAccountGroup, getAccountGroup, updateAccountGroup } from '@/api/modules/groups'
import type { AccountGroup, AccountGroupRef, AccountModelAccess, FastMode } from '@/api/modules/groups'
import { useToast } from '@/composables/useToast'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'

const props = withDefaults(defineProps<{ open: boolean, group: AccountGroup | null, neighbors?: AccountGroupRef[] }>(), { neighbors: () => [] })
const emit = defineEmits<{ close: [], saved: [] }>()
const toast = useToast()
// 预设色取 cprs 的 8 个色相（Tailwind 400 色阶），透明度 70%：cprs 原值的 50% 在白底上只剩约 200 色阶、深色主题下发闷，
// 80% 在列表里偏抢眼；柔和来自颜色本身，各处按原色渲染不再二次混色。color 始终保存完整的 #RRGGBBAA。
const COLORS = ['#60A5FAB3', '#22D3EEB3', '#2DD4BFB3', '#4ADE80B3', '#FBBF24B3', '#FB7185B3', '#A78BFAB3', '#94A3B8B3']
const name = ref(''), description = ref(''), color = ref(COLORS[0]!), colorRow = ref<HTMLElement | null>(null)
const fastMode = ref<FastMode>('default'), allowImage = ref(true), allowSubagents = ref(true)
const access = ref<AccountModelAccess['mode']>('all'), models = ref('')
const error = ref(''), saving = ref(false), conflict = ref(false), unknown = ref(false)
const baseline = ref<AccountGroup | null>(null), latest = ref<AccountGroup | null>(null), checking = ref(false)
let controller = new AbortController()
type GroupFields = Pick<AccountGroup, 'name' | 'description' | 'color' | 'fastMode' | 'allowImageGeneration' | 'allowSubagents' | 'modelAccess'>
function fill(group: GroupFields | null) {
  name.value = group?.name ?? ''; description.value = group?.description ?? ''
  color.value = group?.color.toUpperCase() ?? COLORS[0]!
  fastMode.value = group?.fastMode ?? 'default'; allowImage.value = group?.allowImageGeneration ?? true
  allowSubagents.value = group?.allowSubagents ?? true
  access.value = group?.modelAccess.mode ?? 'all'; models.value = group?.modelAccess.models.join(', ') ?? ''
}
watch([() => props.open, () => props.group?.id], ([open], _, onCleanup) => {
  controller = new AbortController()
  onCleanup(() => controller.abort())
  checking.value = false; saving.value = false
  baseline.value = props.group
  error.value = ''; conflict.value = false; unknown.value = false; latest.value = null
  if (!open) return
  fill(baseline.value)
}, { immediate: true })
const fastOptions = computed(() => ['default', 'enabled', 'ultrafast', 'disabled'].map(value => ({ value, label: t('console.group.fast.' + value) })))
const accessOptions = computed(() => ['all', 'allowlist', 'denylist'].map(value => ({ value, label: t('console.group.access.' + value) })))
function close() {
  if (saving.value) return
  controller.abort()
  if (applied.value) useLatest()
  else emit('close')
}
const conflictView = computed(() => (conflict.value || unknown.value) && !!props.group)
async function checkLatest() {
  if (!props.group || checking.value) return
  const { signal } = controller
  checking.value = true; error.value = ''; latest.value = null
  try {
    const record = await getAccountGroup(props.group.id, { signal, silent: true })
    if (signal.aborted) return
    latest.value = record
    return record
  }
  catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) checking.value = false }
}
const draft = computed<GroupFields>(() => ({
  name: name.value.trim(), description: description.value.trim() || null, color: color.value,
  fastMode: fastMode.value, allowImageGeneration: allowImage.value, allowSubagents: allowSubagents.value,
  modelAccess: { mode: access.value, models: access.value === 'all' ? [] : [...new Set(models.value.split(/[,，\s]+/).filter(Boolean))] },
}))
// 名单和允许/拒绝模式必须一并核对，不能把另一管理员的名单套用到相反的模式。
function fields(group: GroupFields) {
  const { mode, models } = group.modelAccess
  return { name: group.name, description: group.description, color: group.color.toUpperCase(), fastMode: group.fastMode,
    allowImageGeneration: group.allowImageGeneration, allowSubagents: group.allowSubagents,
    modelAccess: [mode, ...mode === 'all' ? [] : [...models].sort()] as [AccountModelAccess['mode'], ...string[]] }
}
// 模型访问范围按标签显示：首项是方式（不限 / 白名单 / 黑名单），其后是模型
function compareItem(path: string[], value: unknown) {
  if (path[0] !== 'modelAccess' || typeof value !== 'string') return
  return ['all', 'allowlist', 'denylist'].includes(value) ? { label: t('console.group.access.' + value) } : { label: value, mono: true }
}
function formatField(path: string[], value: unknown) {
  if (path[0] === 'fastMode') return t('console.group.fast.' + value)
}
const merged = computed(() => baseline.value && latest.value ? mergeConfig(fields(baseline.value), fields(draft.value), fields(latest.value)) : null)
const canKeep = computed(() => merged.value && latest.value && !sameConfig(merged.value, fields(latest.value)))
// 只有本地确实改过且回读后没有待提交字段，才能确认未知结果已生效。远端单独修改的字段不影响确认。
const applied = computed(() => unknown.value && !!baseline.value && !!latest.value && !canKeep.value
  && !sameConfig(fields(baseline.value), fields(draft.value)))
// 读到最新版本后已没有可保留的差异（修改已生效或与最新值相同），底栏只给一个完成按钮
const resolved = computed(() => !!latest.value && !canKeep.value)
const compareLabels = computed(() => ({ name: t('console.group.name'), description: t('console.group.description'), color: t('console.group.color'), fastMode: t('console.group.fastLabel'), allowImageGeneration: t('console.group.vad6f190968'), allowSubagents: t('console.group.vdfee6f98d7'), modelAccess: t('console.group.models') }))
function groupFields(values: ReturnType<typeof fields>): GroupFields {
  const [mode, ...models] = values.modelAccess
  return { ...values, modelAccess: { mode, models } }
}
function rebase(version: AccountGroup, values: ReturnType<typeof fields>) {
  fill(groupFields(values)); baseline.value = version; latest.value = null
}
function acceptLatest() {
  if (!latest.value || !merged.value || !canKeep.value || saving.value || checking.value || error.value) return
  rebase(latest.value, merged.value)
  conflict.value = false; unknown.value = false; error.value = ''
  void save(true)
}
// 使用最新版本即放弃草稿，本身就是确认：直接关闭并让列表刷新到最新版本，不再回到表单。
function useLatest() {
  if (!latest.value) return
  emit('saved'); emit('close')
}
async function save(confirmed = false) {
  if (saving.value || conflict.value || unknown.value) return
  const list = draft.value.modelAccess.models
  const invalidModel = list.some(model => model.includes('*') || new TextEncoder().encode(model).length > 256)
  if (!name.value.trim() || [...name.value.trim()].length > 100) { error.value = t('console.group.nameRequired'); return }
  if (access.value !== 'all' && (!list.length || list.length > 256 || invalidModel)) { error.value = t('console.group.modelsRequired'); return }
  saving.value = true; error.value = ''
  const { signal } = controller
  try {
    if (baseline.value) {
      const current = baseline.value, submitted = draft.value
      const saved = await updateWithMerge({
        signal, confirmed, current, draft: fields(submitted), config: fields, read: checkLatest, rebase,
        update: (version, values) => {
          // 名单排序只用于核对，首次提交保留用户输入顺序。
          const data = version === current ? submitted : groupFields(values)
          return updateAccountGroup({ ...data, id: version.id, expectedUpdatedAt: version.updatedAt }, { signal, silent: true })
        },
      })
      if (signal.aborted) return
      if (!saved) { conflict.value = true; return }
    } else await createAccountGroup(draft.value, { signal, silent: true })
    if (signal.aborted) return
    toast.push(t('console.saved'), 'success'); emit('saved'); emit('close')
  }
  catch (cause) {
    if (signal.aborted || (cause instanceof ApiError && cause.kind === 'cancelled')) return
    conflict.value = !!baseline.value && cause instanceof ApiError && cause.status === 409
    unknown.value = !(cause instanceof ApiError && cause.status && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
    if (conflictView.value) void checkLatest()
    else error.value = operationError(cause)
  }
  finally { if (!signal.aborted) saving.value = false }
}

const isCustom = computed(() => !COLORS.includes(color.value))
const nearGroup = computed(() => {
  const rgb = (hex:string) => [1,3,5].map(offset => parseInt(hex.slice(offset,offset+2),16))
  const selected = rgb(color.value)
  // 颜色提示只使用页面已读取的分组，不为一条辅助提示加载完整目录。
  return props.neighbors.find(group => group.id !== props.group?.id && rgb(group.color).reduce((sum,value,index) => sum + (value-selected[index]!) ** 2,0) < 45 ** 2)
})
</script>
<template>
  <UDialog :open="open" :title="group ? t('console.group.vc9a709e092', { value0: group.name }) : t('console.group.create')" size="md" @close="close">
    <UNotice v-if="error && !conflictView" tone="danger">{{ error }}</UNotice>
    <ReconcilePanel v-if="conflictView" :notice="resolved ? undefined : t(conflict ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice')" :loading="checking" :error="error" :updated-at="latest?.updatedAt" @retry="checkLatest">
      <ConfigComparison v-if="latest && baseline" keep-hint :baseline="fields(baseline)" :before="fields(draft)" :after="fields(latest)" :labels="compareLabels" :format="formatField" :item="compareItem" caption="">
        <template v-if="applied" #applied><UNotice tone="ok">{{ t('console.reconcile.applied') }}</UNotice></template>
      </ConfigComparison>
    </ReconcilePanel>
    <UNotice v-else-if="unknown" tone="warn">{{ t('console.group.createUnknown') }}</UNotice>
    <div v-show="!conflictView" class="gf__body" :inert="saving || conflict || unknown">
      <UFormSection :title="t('console.key.basic')">
        <UFormGrid>
          <UField :label="t('console.guard.ruleFields.name')" required :error="error && !name.trim() ? error : undefined" :hint="group ? t('console.group.vb09fa287ac') : undefined"><UInput v-model="name" :disabled="!!group" :placeholder="t('console.group.vd53be4999e')" :aria-label="t('console.group.vd7e266bdc8')" /></UField>
          <UField :label="t('console.group.color')" :hint="t('console.group.v117dc60994')" :warning="nearGroup ? t('console.group.v59bb393334', { value0: nearGroup.name }) : undefined">
            <div ref="colorRow" class="gf__colors">
              <button v-for="c in COLORS" :key="c" type="button" :style="{ background: c }" :aria-label="c" :aria-pressed="color === c" @click="color = c" />
              <UColorPicker v-slot="{ open: pickerOpen }" v-model="color" :anchor="colorRow">
                <button type="button" class="gf__custom" :class="{ 'is-on': isCustom }" :style="isCustom ? { '--custom': color } : undefined" :title="isCustom ? `${t('console.group.customColor')} ${color}` : t('console.group.customColor')" :aria-label="t('console.group.customColor')" :aria-pressed="isCustom" :aria-expanded="pickerOpen" />
              </UColorPicker>
            </div>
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
      <UButton v-if="conflictView && resolved" variant="primary" @click="useLatest">{{ t('console.reconcile.done') }}</UButton>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <UButton v-else-if="!conflictView" @click="close">{{ t('console.cancel') }}</UButton>
      <template v-if="conflictView && !resolved">
        <UButton :disabled="!latest" @click="useLatest">{{ t('console.reconcile.useLatest') }}</UButton>
        <UButton variant="primary" :disabled="!canKeep" @click="acceptLatest">{{ t('console.reconcile.keepMine') }}</UButton>
      </template>
      <UButton v-else-if="!conflictView" variant="primary" :loading="saving" :disabled="conflict || unknown" @click="save()">{{ t('console.save') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动 */
.gf__body { display: grid; gap: var(--space-5); align-content: start; max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
/* 8 个预设 + 自定义共 9 格，6px 间距保证放进半栏宽度 */
.gf__colors { position: relative; display: flex; gap: 6px; height: var(--control-h); align-items: center; }
.gf__colors button { width: 22px; height: 22px; border: 2px solid var(--surface); border-radius: 6px; box-shadow: 0 0 0 1px var(--line-strong); cursor: pointer; }
.gf__colors button[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--text-2); }
.gf__custom { position: relative; width: 22px; height: 22px; border: 2px solid var(--surface); border-radius: 6px; box-shadow: 0 0 0 1px var(--line-strong); cursor: pointer;
  background: conic-gradient(#ef4444, #f59e0b, #22c55e, #06b6d4, #6366f1, #d946ef, #ef4444); }
/* 未选自定义色时显示彩虹入口；选中自定义色后改为显示该色（半透明垫棋盘格）并带选中描边，点击弹出取色浮层 */
.gf__custom.is-on { box-shadow: 0 0 0 2px var(--text-2);
  background: linear-gradient(var(--custom), var(--custom)), conic-gradient(#d4d7de 25%, #fff 0 50%, #d4d7de 0 75%, #fff 0) 0 0 / 8px 8px; }
</style>
