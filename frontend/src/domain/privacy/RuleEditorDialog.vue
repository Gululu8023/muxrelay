<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Plus, Trash2 } from '@lucide/vue'
import { UBadge, UButton, UDialog, UIconButton, UInput, USelect, USwitch } from '@/ui'
import SettingList from '@/patterns/SettingList.vue'
import SettingRow from '@/patterns/SettingRow.vue'
import type { PrivacyRule, PrivacyScope, PrivacyAction, PrivacyStep } from '@/api/modules/privacy'
import { t } from '@/i18n'
const props = defineProps<{ open: boolean, rule: PrivacyRule | null, otherSteps: number }>()
const emit = defineEmits<{ close: [], save: [rule: PrivacyRule] }>()
const blankStep = (): PrivacyStep => ({ scope: 'request_body', selector: '$', action: 'regex_replace', pattern: '', replacement: '', value: null, replaceAll: true, caseInsensitive: false, multiLine: false })
const draft = ref<PrivacyRule>({ id: '', name: '', enabled: true, steps: [blankStep()] })
const selected = ref(0), values = ref<string[]>([]), error = ref('')
watch(() => props.open, open => {
  if (!open) return
  draft.value = props.rule ? JSON.parse(JSON.stringify(props.rule)) : { id: crypto.randomUUID(), name: '', enabled: true, steps: [blankStep()] }
  values.value = draft.value.steps.map(step => JSON.stringify(step.value)); selected.value = 0; error.value = ''
})
const step = computed(() => draft.value.steps[selected.value]!)
const total = computed(() => props.otherSteps + draft.value.steps.length)
const scopes: PrivacyScope[] = ['turn_metadata', 'desktop_git_context', 'environment_text', 'request_body', 'request_header']
const MAX_STEPS = 32
const atLimit = computed(() => total.value >= MAX_STEPS)
const needsPattern = computed(() => step.value.action === 'regex_replace' || step.value.action === 'rename_key')
const selectors: Record<PrivacyScope, string[]> = {
  request_body: ['$.instructions', '$.input[*].content', '$.metadata'], request_header: ['x-device-id', 'user-agent', 'x-client-request-id'],
  turn_metadata: ['$.workspace'], desktop_git_context: ['$.remotes', '$.branch'], environment_text: ['$.cwd', '$.shell'],
}
const common = computed(() => selectors[step.value.scope].map(value => ({ label: value, value })))
const pick = ref('')
function pickCommon(value: string) { if (value) step.value.selector = value; pick.value = '' }
function summary(item: PrivacyStep) { return t('console.privacy.scopeLabel.' + item.scope) + ' · ' + t('console.privacy.action.' + item.action) }
const actions: PrivacyAction[] = ['regex_replace', 'set_value', 'rename_key', 'remove_field']
// pattern 在正则替换／重命名里是匹配表达式，在删除字段里 null 表示无条件删除、字符串表示条件表达式。
// 切换动作时把未填写的空串与 null 互换，避免从正则切到删除字段后变成「条件删除且表达式为空」。
function setAction(value: PrivacyAction) {
  const item = step.value
  if (value === 'remove_field' && item.action !== 'remove_field' && item.pattern === '') item.pattern = null
  else if (value !== 'remove_field' && item.action === 'remove_field' && item.pattern === null) item.pattern = ''
  item.action = value
}
function add() { if (total.value >= 32) return; draft.value.steps.push(blankStep()); values.value.push('null'); selected.value = draft.value.steps.length - 1 }
function remove(index: number) { draft.value.steps.splice(index, 1); values.value.splice(index, 1); selected.value = Math.min(selected.value, draft.value.steps.length - 1) }
function save() {
  error.value = ''
  if (!draft.value.name.trim() || new TextEncoder().encode(draft.value.name.trim()).length > 192) { error.value = t('console.privacy.nameInvalid'); return }
  // 合并后可能已超出上限：超限时只允许不增加总步骤数的修改，让操作者能逐步删减而不是只能整条删除
  const before = props.otherSteps + (props.rule?.steps.length ?? 0)
  if ((total.value > MAX_STEPS && total.value > before) || !draft.value.steps.length) { error.value = t('console.privacy.stepsInvalid'); return }
  const next = JSON.parse(JSON.stringify(draft.value)) as PrivacyRule
  for (const [index, item] of next.steps.entries()) {
    if (!item.selector.trim()) { selected.value = index; error.value = t('console.privacy.selectorRequired'); return }
    if (item.action === 'set_value') {
      try { item.value = JSON.parse(values.value[index]!) }
      catch { selected.value = index; error.value = t('console.privacy.jsonInvalid'); return }
      item.pattern = null
    } else item.value = null
  }
  // Rust 正则和 JSONPath 的语义由服务端验证，不以浏览器 RegExp 的成功代替生产编译。
  next.name = next.name.trim(); emit('save', next)
}
</script>
<template>
  <!-- 顶部是整条规则的名称与启用；下方左侧步骤列表 + 右侧当前步骤的设置行，整体固定高度、两栏各自滚动。
       动作是枚举而非开关，右栏只显示当前动作用到的字段，切换动作不改变弹窗尺寸 -->
  <UDialog :open="open" :title="rule ? t('console.privacy.v9477f5647a', { value0: rule.name }) : t('console.privacy.va0a31375a5')" size="xl" @close="emit('close')">
    <div class="re">
      <div class="re__rule">
        <UInput v-model="draft.name" class="re__name" :placeholder="t('console.privacy.name') + ' · ' + t('console.privacy.v95369b7e52')" :aria-label="t('console.privacy.name')" />
        <label class="re__on"><USwitch v-model="draft.enabled" :label="t('console.privacy.v78df930d18')" /><span>{{ t('console.privacy.v78df930d18') }}</span></label>
      </div>
      <aside class="re__steps" :aria-label="t('console.privacy.vcb5922e02a')">
        <div class="re__steps-head"><b>{{ t('common.v4ec7d4554d') }}</b><UButton size="sm" variant="ghost" :disabled="atLimit" :title="atLimit ? t('console.privacy.v7dc4342434') : ''" @click="add"><template #icon><Plus :size="13" /></template>{{ t('console.add') }}</UButton></div>
        <ol>
          <li v-for="(s, i) in draft.steps" :key="i">
            <button type="button" class="re__step" :class="{ 'is-on': i === selected }" @click="selected = i">
              <UBadge :tone="i === selected ? 'accent' : 'neutral'">{{ i + 1 }}</UBadge>
              <span>{{ summary(s) }}</span>
            </button>
            <UIconButton v-if="draft.steps.length > 1" :label="t('console.privacy.v0cae3e8b09')" size="sm" tone="danger" @click="remove(i)"><Trash2 :size="14" /></UIconButton>
          </li>
        </ol>
        <p class="faint re__hint">{{ t('console.privacy.vafc7325767') }} {{ total }} / {{ MAX_STEPS }} {{ t('console.privacy.va621b7cd7a') }}</p>
      </aside>

      <section class="re__form">
        <SettingList :bleed="false" :title="t('console.privacy.vc0f4f911c7', { value0: selected + 1 })" :description="summary(step)">
          <SettingRow id="re-scope" :label="t('console.privacy.scope')"><USelect v-model="step.scope" :options="scopes.map(value => ({ value, label: t('console.privacy.scopeLabel.' + value) }))" :aria-label="t('console.privacy.scope')" /></SettingRow>
          <SettingRow id="re-action" :label="t('console.audit.fields.action')"><USelect :model-value="step.action" :options="actions.map(value => ({ value, label: t('console.privacy.action.' + value) }))" :aria-label="t('console.audit.fields.action')" @update:model-value="setAction" /></SettingRow>
          <SettingRow id="re-selected" :label="t('console.privacy.selector')" :description="t('console.privacy.v93059438f7')">
            <template #below><div class="re__sel"><UInput v-model="step.selector" placeholder="$.input[*].content" :aria-label="t('console.privacy.selector')" mono /><USelect v-model="pick" :options="[{ label: t('console.privacy.ve56195638e'), value: '' }, ...common]" :aria-label="t('console.privacy.ve56195638e')" @update:model-value="pickCommon" /></div></template>
          </SettingRow>
          <template v-if="needsPattern">
            <SettingRow id="re-pat" :label="t('console.privacy.pattern')" :description="t('console.privacy.v63717bb379')">
              <template #below><UInput :model-value="step.pattern ?? ''" :aria-label="t('console.privacy.pattern')" mono @update:model-value="v => (step.pattern = v)" /></template>
            </SettingRow>
            <SettingRow id="re-rep" :label="t('console.privacy.v7d37f05964')" :description="t('console.privacy.v7897298b6f')">
              <template #below><UInput v-model="step.replacement" :aria-label="t('console.privacy.replacement')" mono /></template>
            </SettingRow>
            <SettingRow id="re-all" :label="t('console.privacy.v53d980c86d')" :description="t('console.privacy.v9a2a289376')"><USwitch :model-value="!!step.replaceAll" :label="t('console.privacy.v53d980c86d')" @update:model-value="v => (step.replaceAll = v)" /></SettingRow>
            <SettingRow id="re-ci" :label="t('console.privacy.caseInsensitive')"><USwitch v-model="step.caseInsensitive" :label="t('console.privacy.caseInsensitive')" /></SettingRow>
            <SettingRow id="re-ml" :label="t('console.privacy.vd02f84190c')" :description="t('console.privacy.v07b1c12628')"><USwitch :model-value="!!step.multiLine" :label="t('console.privacy.vd02f84190c')" @update:model-value="v => (step.multiLine = v)" /></SettingRow>
          </template>
          <SettingRow v-else-if="step.action === 'set_value'" id="re-val" :label="t('console.privacy.vdea5b2414a')" :description="t('console.privacy.vbb2f421cf0')">
            <template #below><textarea :value="values[selected] ?? ''" rows="5" class="mono re__area" :aria-label="t('console.privacy.va803e9a16b')" @input="values[selected] = ($event.target as HTMLTextAreaElement).value" /></template>
          </SettingRow>
          <template v-else>
            <SettingRow id="re-rmif" :label="t('console.privacy.vd265e973ad')" :description="t('console.privacy.v1a35c572f3')"><USwitch :model-value="step.pattern !== null" :label="t('console.privacy.vd265e973ad')" @update:model-value="v => (step.pattern = v ? '' : null)" /></SettingRow>
            <SettingRow v-if="step.pattern !== null" id="re-cond" :label="t('console.privacy.v0e95b844ae')" :description="t('console.privacy.vaf33e62808')">
              <template #below><UInput :model-value="step.pattern" :aria-label="t('console.privacy.v0e95b844ae')" mono @update:model-value="v => (step.pattern = v)" /></template>
            </SettingRow>
          </template>
        </SettingList>
      </section>
    </div>

    <template #footer>
      <span v-if="error" class="re__err" role="alert">{{ error }}</span>
      <!-- 弹窗只把规则写入页面草稿，真正保存在页面的「保存修改」 -->
      <span v-else class="re__hint-foot faint">{{ t('console.privacy.editorHint') }}</span>
      <UButton @click="emit('close')">{{ t('console.cancel') }}</UButton>
      <UButton variant="primary" @click="save">{{ t('console.privacy.vb5aa919e9a') }}</UButton>
    </template>
  </UDialog>
</template>

<style scoped>
/* 正文内边距由两栏各自负责；整体固定高度，两栏各自滚动 */
.re { display: grid; grid-template-columns: 240px minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); height: min(600px, 72vh); margin: calc(var(--space-4) * -1); }
@container (max-width: 720px) { .re { grid-template-columns: 1fr; grid-template-rows: none; height: auto; } }
.re__rule { grid-column: 1 / -1; display: flex; align-items: center; gap: var(--space-4); padding: var(--space-3) var(--space-4); border-bottom: 1px solid var(--line); }
.re__name { flex: 1; min-width: 0; }
.re__on { display: inline-flex; align-items: center; gap: var(--space-2); flex: none; font-size: var(--text-sm); font-weight: 550; color: var(--text-2); cursor: pointer; }
.re__steps { display: flex; flex-direction: column; min-height: 0; padding: var(--space-3); border-right: 1px solid var(--line); background: var(--surface-2); }
.re__steps-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: var(--space-2); }
.re__steps ol { flex: 1; min-height: 0; margin: 0; padding: 0 2px 0 0; list-style: none; display: grid; gap: 4px; overflow: auto; align-content: start; }
.re__steps li { display: flex; align-items: center; gap: 2px; }
.re__step { flex: 1; display: flex; align-items: center; gap: 8px; min-width: 0; padding: 7px 8px; border: 0; border-radius: var(--radius-md); background: none; color: var(--text-2); text-align: left; cursor: pointer; font-size: var(--text-sm); }
.re__step:hover { background: var(--surface-hover); }
.re__step.is-on { background: var(--accent-soft); color: var(--accent-text); }
.re__step span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.re__hint { margin-top: var(--space-3); font-size: var(--fs-hint); }
.re__form { min-width: 0; overflow: auto; padding-bottom: var(--space-3); }
.re__sel { display: grid; grid-template-columns: minmax(0, 1fr) 160px; gap: var(--space-2); }
.re__sel :deep(.u-select), .re__sel :deep(.u-select select) { width: 100%; }
.re__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-xs); resize: vertical; }
.re__hint-foot { margin-right: auto; font-size: var(--text-sm); }
.re__err { margin-right: auto; color: var(--danger); font-size: var(--text-sm); }
</style>
