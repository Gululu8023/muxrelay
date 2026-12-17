<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ChevronRight, Plus, Trash2 } from '@lucide/vue'
import { UBadge, UButton, UDialog, UField, UFormGrid, UIconButton, UInput, USelect, USwitch } from '@/ui'
import type { PrivacyRule, PrivacyScope, PrivacyAction, PrivacyStep } from '@/api/modules/privacy'
import { t } from '@/i18n'
const props = defineProps<{ open: boolean, rule: PrivacyRule | null, otherSteps: number }>()
const emit = defineEmits<{ close: [], save: [rule: PrivacyRule] }>()
const blankStep = (): PrivacyStep => ({ scope: 'request_body', selector: '$', action: 'regex_replace', pattern: '', replacement: '', value: null, replaceAll: true, caseInsensitive: false, multiLine: false })
const draft = ref<PrivacyRule>({ id: '', name: '', enabled: true, steps: [blankStep()] })
// 当前展开的步骤；null 表示全部收起。展开区只渲染这一步，其字段经 step 读写。
const selected = ref<number | null>(0), values = ref<string[]>([]), error = ref('')
watch(() => props.open, open => {
  if (!open) return
  draft.value = props.rule ? JSON.parse(JSON.stringify(props.rule)) : { id: crypto.randomUUID(), name: '', enabled: true, steps: [blankStep()] }
  values.value = draft.value.steps.map(step => JSON.stringify(step.value)); selected.value = 0; error.value = ''
})
const step = computed(() => draft.value.steps[selected.value ?? 0]!)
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
function remove(index: number) {
  draft.value.steps.splice(index, 1); values.value.splice(index, 1)
  // 删除展开中的步骤后全部收起；删除前面的步骤时，展开项随之前移一位。
  const open = selected.value
  selected.value = open === null || open === index ? null : open > index ? open - 1 : open
}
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
  <!-- 单栏：顶部是整条规则的名称与启用，下方按执行顺序排列步骤卡片，同一时间最多展开一步，点击展开中的步骤可收起，其余收成一行摘要。
       动作是枚举而非开关，展开的步骤只显示当前动作用到的字段；弹窗高度随内容变化 -->
  <UDialog :open="open" :title="rule ? t('console.privacy.v9477f5647a', { value0: rule.name }) : t('console.privacy.va0a31375a5')" size="lg" @close="emit('close')">
    <div class="re">
      <div class="re__rule">
        <UInput v-model="draft.name" class="re__name" :placeholder="t('console.privacy.name') + ' · ' + t('console.privacy.v95369b7e52')" :aria-label="t('console.privacy.name')" />
        <label class="re__on"><USwitch v-model="draft.enabled" :label="t('console.privacy.v78df930d18')" /><span>{{ t('console.privacy.v78df930d18') }}</span></label>
      </div>
      <section class="re__steps" :aria-label="t('console.privacy.vcb5922e02a')">
        <div class="re__steps-head"><b>{{ t('common.v4ec7d4554d') }}</b><UButton size="sm" variant="ghost" :disabled="atLimit" :title="atLimit ? t('console.privacy.v7dc4342434') : ''" @click="add"><template #icon><Plus :size="13" /></template>{{ t('console.add') }}</UButton></div>
        <ol>
          <li v-for="(s, i) in draft.steps" :key="i" class="re__step" :class="{ 'is-on': i === selected }">
            <div class="re__step-head">
              <button type="button" class="re__toggle" :aria-expanded="i === selected" @click="selected = i === selected ? null : i">
                <UBadge :tone="i === selected ? 'accent' : 'neutral'">{{ i + 1 }}</UBadge>
                <span class="re__sum">{{ summary(s) }}</span>
                <span v-if="i !== selected && s.selector" class="re__selector mono faint">{{ s.selector }}</span>
                <ChevronRight :size="15" class="re__chevron" aria-hidden="true" />
              </button>
              <UIconButton v-if="draft.steps.length > 1" :label="t('console.privacy.v0cae3e8b09')" size="sm" tone="danger" @click="remove(i)"><Trash2 :size="14" /></UIconButton>
            </div>
            <div v-if="i === selected" class="re__body">
              <UFormGrid>
                <UField :label="t('console.privacy.scope')"><USelect v-model="step.scope" :options="scopes.map(value => ({ value, label: t('console.privacy.scopeLabel.' + value) }))" :aria-label="t('console.privacy.scope')" /></UField>
                <UField :label="t('console.audit.fields.action')"><USelect :model-value="step.action" :options="actions.map(value => ({ value, label: t('console.privacy.action.' + value) }))" :aria-label="t('console.audit.fields.action')" @update:model-value="setAction" /></UField>
                <UField :label="t('console.privacy.selector')" :hint="t('console.privacy.v93059438f7')" required span>
                  <div class="re__sel"><UInput v-model="step.selector" placeholder="$.input[*].content" :aria-label="t('console.privacy.selector')" mono /><USelect v-model="pick" :options="[{ label: t('console.privacy.ve56195638e'), value: '' }, ...common]" :aria-label="t('console.privacy.ve56195638e')" @update:model-value="pickCommon" /></div>
                </UField>
                <template v-if="needsPattern">
                  <UField :label="t('console.privacy.pattern')" :hint="t('console.privacy.v63717bb379')" required span><UInput :model-value="step.pattern ?? ''" :aria-label="t('console.privacy.pattern')" mono @update:model-value="v => (step.pattern = v)" /></UField>
                  <UField :label="t('console.privacy.v7d37f05964')" :hint="t('console.privacy.v7897298b6f')" span><UInput v-model="step.replacement" :aria-label="t('console.privacy.replacement')" mono /></UField>
                </template>
                <UField v-else-if="step.action === 'set_value'" :label="t('console.privacy.vdea5b2414a')" :hint="t('console.privacy.vbb2f421cf0')" span>
                  <textarea :value="values[i] ?? ''" rows="4" class="mono re__area" :aria-label="t('console.privacy.va803e9a16b')" @input="values[i] = ($event.target as HTMLTextAreaElement).value" />
                </UField>
                <template v-else>
                  <div class="re__flags re__span">
                    <label :title="t('console.privacy.v1a35c572f3')"><USwitch :model-value="step.pattern !== null" :label="t('console.privacy.vd265e973ad')" @update:model-value="v => (step.pattern = v ? '' : null)" /><span>{{ t('console.privacy.vd265e973ad') }}</span></label>
                  </div>
                  <UField v-if="step.pattern !== null" :label="t('console.privacy.v0e95b844ae')" :hint="t('console.privacy.vaf33e62808')" span><UInput :model-value="step.pattern" :aria-label="t('console.privacy.v0e95b844ae')" mono @update:model-value="v => (step.pattern = v)" /></UField>
                </template>
              </UFormGrid>
              <!-- 匹配选项都是开关，并排成一行，说明放在悬停提示 -->
              <div v-if="needsPattern" class="re__flags">
                <label :title="t('console.privacy.v9a2a289376')"><USwitch :model-value="!!step.replaceAll" :label="t('console.privacy.v53d980c86d')" @update:model-value="v => (step.replaceAll = v)" /><span>{{ t('console.privacy.v53d980c86d') }}</span></label>
                <label><USwitch v-model="step.caseInsensitive" :label="t('console.privacy.caseInsensitive')" /><span>{{ t('console.privacy.caseInsensitive') }}</span></label>
                <label :title="t('console.privacy.v07b1c12628')"><USwitch :model-value="!!step.multiLine" :label="t('console.privacy.vd02f84190c')" @update:model-value="v => (step.multiLine = v)" /><span>{{ t('console.privacy.vd02f84190c') }}</span></label>
              </div>
            </div>
          </li>
        </ol>
        <p class="faint re__hint">{{ t('console.privacy.vafc7325767') }} {{ total }} / {{ MAX_STEPS }} {{ t('console.privacy.va621b7cd7a') }}</p>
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
.re { display: grid; gap: var(--space-4); }
.re__rule { display: flex; align-items: center; gap: var(--space-4); }
.re__name { flex: 1; min-width: 0; }
.re__on, .re__flags label { display: inline-flex; align-items: center; gap: var(--space-2); flex: none; font-size: var(--text-sm); font-weight: 550; color: var(--text-2); cursor: pointer; }
.re__steps { display: grid; gap: var(--space-2); }
.re__steps-head { display: flex; align-items: center; justify-content: space-between; }
.re__steps ol { margin: 0; padding: 0; list-style: none; display: grid; gap: var(--space-2); }
.re__step { border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); overflow: hidden; }
.re__step.is-on { border-color: var(--line-strong); }
.re__step-head { display: flex; align-items: center; gap: 2px; padding-right: var(--space-2); }
.re__toggle { flex: 1; display: flex; align-items: center; gap: var(--space-2); min-width: 0; padding: var(--space-2) var(--space-3); border: 0; background: none; color: var(--text-2); text-align: left; cursor: pointer; font-size: var(--text-sm); }
.re__step.is-on .re__toggle { color: var(--text); font-weight: 600; }
.re__toggle:hover { color: var(--text); background: var(--surface-hover); }
.re__chevron { flex: none; margin-left: auto; color: var(--text-3); transition: transform var(--dur-fast) var(--ease); }
.re__step.is-on .re__chevron { transform: rotate(90deg); }
.re__sum { flex: none; white-space: nowrap; }
.re__selector { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); }
.re__body { display: grid; gap: var(--space-4); padding: var(--space-3) var(--space-3) var(--space-4); border-top: 1px solid var(--line); }
.re__flags { display: flex; flex-wrap: wrap; gap: var(--space-2) var(--space-5); }
.re__span { grid-column: 1 / -1; }
.re__sel { display: grid; grid-template-columns: minmax(0, 1fr) 160px; gap: var(--space-2); }
.re__sel :deep(.u-select), .re__sel :deep(.u-select select) { width: 100%; }
.re__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-xs); resize: vertical; }
.re__hint { font-size: var(--fs-hint); }
.re__hint-foot { margin-right: auto; font-size: var(--text-sm); }
.re__err { margin-right: auto; color: var(--danger); font-size: var(--text-sm); }
</style>
