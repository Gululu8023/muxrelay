<script setup lang="ts">
import { ArrowRight, ChevronRight, Info, Settings2 } from '@lucide/vue'
import { computed, ref } from 'vue'
import { UBadge, UButton, UCard } from '@/ui'
import { useGuardState } from './state'
import { t } from '@/i18n'

type ConfigGroup = 'local' | 'lock' | 'learning'
type Tab = 'overview' | 'events' | 'records' | 'rules' | 'learning'
const emit = defineEmits<{ config: [group: ConfigGroup], navigate: [tab: Tab] }>()
const { data: settings } = useGuardState()
const g = (key: string) => t('console.guard.guide.' + key)

// 只能从现有配置读出「是否启用」和「运行模式」，所以只标出当前所在的一步，不推断第 2、3 步是否完成。
const currentStep = computed(() => {
  const config = settings.value?.config
  return !config?.enabled ? null : config.mode === 'observe' ? 'observe' : 'enforce'
})
const ROLLOUT = [
  { key: 'observe', action: { label: 'openConfig', config: 'local' } },
  { key: 'review', action: { label: 'goto.records', tab: 'records' } },
  { key: 'tune', action: { label: 'goto.rules', tab: 'rules' } },
  { key: 'enforce', action: { label: 'openConfig', config: 'local' } },
] as const
function run(action: (typeof ROLLOUT)[number]['action']) { if ('tab' in action) emit('navigate', action.tab); else emit('config', action.config) }
const FLOW = ['body', 'score', 'action', 'finish']
// 配置类章节与审查配置弹窗的三张卡片一一对应：运行设置、本地判定在弹窗顶部，拒绝反馈由会话限制入口打开并滚动到对应卡片。
const CONFIG_SECTIONS = [
  { key: 'runtime', group: 'local', items: ['enabled', 'mode'] },
  { key: 'local', group: 'local', items: ['action', 'strict'] },
  { key: 'feedback', group: 'lock', items: ['terminal', 'lock', 'refusal', 'evidence'] },
] as const
const LEARNING = ['evidence', 'draft', 'audit', 'publish']
const TOC = [
  { group: 'start', sections: ['rollout', 'flow'] },
  { group: 'config', sections: ['runtime', 'local', 'feedback'] },
  { group: 'ops', sections: ['learning', 'reading'] },
  { group: 'reference', sections: ['coverage', 'faq'] },
]

// 本组件即滚动容器：目录吸顶，滚动时高亮最后一个顶边越过容器顶部的章节。
const root = ref<HTMLElement | null>(null), active = ref('rollout')
const SPY_OFFSET = 24
function spy() {
  const el = root.value
  if (!el) return
  const top = el.getBoundingClientRect().top + SPY_OFFSET
  const atBottom = el.scrollTop + el.clientHeight >= el.scrollHeight - 2
  const sections = TOC.flatMap(group => group.sections)
  active.value = atBottom ? sections.at(-1)! : sections.filter(id => (el.querySelector<HTMLElement>('#gg-' + id)?.getBoundingClientRect().top ?? Infinity) <= top).at(-1) ?? sections[0]!
}
function jump(id: string) { root.value?.querySelector('#gg-' + id)?.scrollIntoView({ behavior: 'smooth', block: 'start' }) }
</script>

<template>
  <div ref="root" class="gg" @scroll.passive="spy">
    <nav class="gg__toc" :aria-label="t('console.guard.tabs.guide')">
      <template v-for="group in TOC" :key="group.group">
        <span class="gg__toc-group">{{ g('toc.' + group.group) }}</span>
        <button v-for="id in group.sections" :key="id" type="button" :class="{ 'is-on': active === id }" :aria-current="active === id ? 'true' : undefined" @click="jump(id)">{{ g(id + '.title') }}</button>
      </template>
    </nav>

    <div class="gg__main">
      <UCard id="gg-rollout" :title="g('rollout.title')" :description="g('rollout.intro')">
        <ol class="gg__steps">
          <li v-for="(step, i) in ROLLOUT" :key="step.key" :class="{ 'is-current': currentStep === step.key }">
            <div class="gg__step-head"><span class="gg__n">{{ i + 1 }}</span><b>{{ g('rollout.steps.' + step.key + '.title') }}</b><UBadge v-if="currentStep === step.key" tone="accent">{{ g('current') }}</UBadge></div>
            <p>{{ g('rollout.steps.' + step.key + '.body') }}</p>
            <button type="button" class="gg__link" @click="run(step.action)">{{ g(step.action.label) }}<ChevronRight :size="13" /></button>
          </li>
        </ol>
        <p class="gg__note"><Info :size="14" />{{ g('rollout.note') }}</p>
      </UCard>

      <UCard id="gg-flow" :title="g('flow.title')" :description="g('flow.intro')">
        <ol class="gg__tl">
          <li v-for="(key, i) in FLOW" :key="key">
            <span class="gg__n">{{ i + 1 }}</span>
            <div><b>{{ g('flow.steps.' + key + '.title') }}</b><p>{{ g('flow.steps.' + key + '.body') }}</p></div>
          </li>
        </ol>
      </UCard>

      <UCard v-for="section in CONFIG_SECTIONS" :id="'gg-' + section.key" :key="section.key" :title="g(section.key + '.title')" :description="g(section.key + '.intro')">
        <template #actions><UButton size="sm" @click="emit('config', section.group)"><template #icon><Settings2 :size="14" /></template>{{ g('openConfig') }}</UButton></template>
        <dl class="gg__dl">
          <template v-for="item in section.items" :key="item"><dt>{{ g(section.key + '.items.' + item + '.title') }}</dt><dd>{{ g(section.key + '.items.' + item + '.body') }}</dd></template>
        </dl>
      </UCard>

      <UCard id="gg-learning" :title="g('learning.title')" :description="g('learning.intro')">
        <template #actions><UButton size="sm" @click="emit('navigate', 'learning')">{{ g('goto.learning') }}<ArrowRight :size="14" /></UButton></template>
        <ol class="gg__chain">
          <li v-for="(key, i) in LEARNING" :key="key">
            <div><b>{{ g('learning.steps.' + key + '.title') }}</b><span>{{ g('learning.steps.' + key + '.body') }}</span></div>
            <ChevronRight v-if="i < LEARNING.length - 1" :size="16" class="gg__arrow" aria-hidden="true" />
          </li>
        </ol>
        <p class="gg__note"><Info :size="14" />{{ g('learning.note') }}</p>
      </UCard>

      <UCard id="gg-reading" :title="g('reading.title')">
        <div class="gg__tiles">
          <div v-for="item in (['overview', 'events', 'records', 'rules'] as const)" :key="item" class="gg__tile">
            <b>{{ g('reading.' + item + '.title') }}</b>
            <p>{{ g('reading.' + item + '.body') }}</p>
            <button type="button" class="gg__link" @click="emit('navigate', item)">{{ g('goto.' + item) }}<ChevronRight :size="13" /></button>
          </div>
        </div>
      </UCard>

      <UCard id="gg-coverage" :title="g('coverage.title')"><p class="gg__text">{{ g('coverage.text') }}</p></UCard>

      <UCard id="gg-faq" :title="g('faq.title')">
        <div class="gg__faq">
          <details v-for="item in ['zeroScore', 'coverage', 'lockOff', 'missing', 'redaction']" :key="item"><summary><ChevronRight :size="14" class="gg__caret" />{{ g('faq.items.' + item + '.title') }}</summary><p>{{ g('faq.items.' + item + '.body') }}</p></details>
        </div>
      </UCard>
    </div>
  </div>
</template>

<style scoped>
/* 左侧吸顶目录 + 正文。说明在弹窗内展示，断点按弹窗宽度（UDialog 是尺寸容器）而非视口计算 */
.gg { flex: 1; min-height: 0; overflow: auto; display: grid; grid-template-columns: 160px minmax(0, 1fr); gap: var(--space-5); align-items: start; }
@container (max-width: 760px) { .gg { grid-template-columns: minmax(0, 1fr); } .gg__toc { display: none; } }
.gg__toc { position: sticky; top: 0; display: grid; gap: 2px; padding: var(--space-3); border-radius: var(--radius-lg); background: var(--surface); border: 1px solid var(--line); }
.gg__toc-group { padding: var(--space-3) var(--space-2) var(--space-1); font-size: var(--text-xs); font-weight: 600; color: var(--text-3); }
.gg__toc-group:first-child { padding-top: 0; }
.gg__toc button { padding: 6px var(--space-3); border: 0; border-radius: var(--radius-md); background: none; color: var(--text-2); font: inherit; font-size: var(--text-sm); text-align: left; cursor: pointer; }
.gg__toc button:hover { background: var(--surface-hover); }
.gg__toc button.is-on { background: var(--accent-soft); color: var(--accent-text); font-weight: 600; }
.gg__main { display: grid; gap: var(--space-4); min-width: 0; padding-bottom: var(--space-6); }
.gg__main > * { scroll-margin-top: var(--space-2); }
.gg__main p { margin: 0; }

.gg__n { display: inline-grid; place-items: center; flex: none; width: 22px; height: 22px; border-radius: 50%; background: var(--surface-2); color: var(--text-2); font-size: var(--text-xs); font-weight: 650; }
.gg__link { display: inline-flex; align-items: center; gap: 2px; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; font-size: var(--text-sm); font-weight: 550; cursor: pointer; }
.gg__link:hover { text-decoration: underline; }
.gg__note { display: flex; align-items: flex-start; gap: 6px; margin-top: var(--space-3) !important; font-size: var(--text-sm); color: var(--text-3); }
.gg__note svg { flex: none; margin-top: 2px; }

/* 上线流程：四步横排，当前所在步骤用强调色描边 */
.gg__steps { margin: 0; padding: 0; list-style: none; display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: var(--space-3); }
.gg__steps li { display: grid; gap: var(--space-2); align-content: start; padding: var(--space-3); border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface-2); }
.gg__steps li.is-current { border-color: var(--accent); background: var(--accent-soft); }
.gg__steps li.is-current .gg__n { background: var(--accent); color: var(--accent-contrast); }
.gg__step-head { display: flex; align-items: center; gap: var(--space-2); }
.gg__steps p { font-size: var(--text-sm); color: var(--text-2); line-height: 1.5; }

/* 处理链路：编号竖向时间线，与请求详情的尝试时间线同一形式 */
.gg__tl { margin: 0; padding: 0; list-style: none; display: grid; }
.gg__tl li { position: relative; display: flex; gap: var(--space-3); padding-bottom: var(--space-4); }
.gg__tl li:last-child { padding-bottom: 0; }
.gg__tl li:not(:last-child)::before { content: ''; position: absolute; left: 10px; top: 26px; bottom: 4px; width: 2px; background: var(--line); }
.gg__tl b { display: block; margin-bottom: 2px; }
.gg__tl p { font-size: var(--text-sm); color: var(--text-2); line-height: 1.5; }

/* 配置说明：左侧为配置弹窗中的名称，右侧解释 */
.gg__dl { margin: 0; display: grid; grid-template-columns: 150px minmax(0, 1fr); }
@container (max-width: 560px) { .gg__dl { grid-template-columns: minmax(0, 1fr); } .gg__dl dd { padding-top: 0; border-top: 0; } }
.gg__dl dt, .gg__dl dd { margin: 0; padding: var(--space-3) 0; border-top: 1px solid var(--line); }
.gg__dl dt:first-of-type, .gg__dl dt:first-of-type + dd { border-top: 0; padding-top: 0; }
.gg__dl dt { padding-right: var(--space-4); font-weight: 600; color: var(--text); }
.gg__dl dd { font-size: var(--text-sm); color: var(--text-2); line-height: 1.6; }

.gg__chain { margin: 0; padding: 0; list-style: none; display: flex; flex-wrap: wrap; align-items: stretch; gap: var(--space-2); }
.gg__chain li { min-width: 140px; }
.gg__chain li { flex: 1; display: flex; align-items: stretch; gap: var(--space-2); min-width: 0; }
.gg__chain li > div { flex: 1; display: grid; gap: 2px; align-content: start; min-width: 0; padding: var(--space-2) var(--space-3); border-radius: var(--radius-md); background: var(--surface-2); }
.gg__chain span { font-size: var(--text-xs); color: var(--text-3); }
.gg__arrow { flex: none; align-self: center; color: var(--text-3); }

.gg__tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: var(--space-3); }
.gg__tile { display: grid; gap: var(--space-2); align-content: start; padding: var(--space-3) var(--space-4); border: 1px solid var(--line); border-radius: var(--radius-md); }
.gg__tile p, .gg__text { font-size: var(--text-sm); color: var(--text-2); line-height: 1.6; }

.gg__faq { display: grid; }
.gg__faq details { border-top: 1px solid var(--line); }
.gg__faq details:first-child { border-top: 0; }
.gg__faq summary { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-3) 0; font-weight: 600; cursor: pointer; list-style: none; }
.gg__faq summary::-webkit-details-marker { display: none; }
.gg__caret { flex: none; color: var(--text-3); transition: transform var(--dur-fast) var(--ease); }
.gg__faq details[open] .gg__caret { transform: rotate(90deg); }
.gg__faq details p { padding: 0 0 var(--space-3) 22px; font-size: var(--text-sm); color: var(--text-2); line-height: 1.6; }
</style>
