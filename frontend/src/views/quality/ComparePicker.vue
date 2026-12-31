<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Check, ChevronDown, LayoutGrid, Search } from '@lucide/vue'
import { t } from '@/i18n'
import { UButton, UInput } from '@/ui'
import ArtThumb from './ArtThumb.vue'
import { summaryOf } from './present'
import { COMPARE_LIMIT, type Bench } from './useBench'

/** 选择参与对比的账号，勾选后立即生效。只列出测过当前题目的账号，与左侧用来决定检测对象的勾选互不影响。 */
const props = defineProps<{ bench: Bench }>()
const b = props.bench, s = b.s
const root = ref<HTMLElement>(), open = ref(false), search = ref('')
const list = computed(() => b.candidates.filter(x => x.name.toLowerCase().includes(search.value.trim().toLowerCase())))
const full = computed(() => s.versus.length >= COMPARE_LIMIT)
function show() { b.preselect(); search.value = ''; open.value = true }
function outside(e: MouseEvent) { if (!root.value?.contains(e.target as Node)) open.value = false }
onMounted(() => document.addEventListener('mousedown', outside))
onBeforeUnmount(() => document.removeEventListener('mousedown', outside))
defineExpose({ show })
</script>

<template>
  <div ref="root" class="cp" @keydown.esc.stop="open = false">
    <UButton aria-haspopup="dialog" :aria-expanded="open" @click="open ? open = false : show()"><LayoutGrid :size="15" />{{ b.comparing ? t('quality.compareCount', { n: s.versus.length }) : t('quality.compare') }}<ChevronDown :size="15" /></UButton>
    <div v-if="open" class="cp__panel" role="dialog" :aria-label="t('quality.comparePick')">
      <header><b>{{ t('quality.comparePick') }}</b><small :class="{ 'is-full': full }">{{ full ? t('quality.compareFull', { n: COMPARE_LIMIT }) : t('quality.picked', { n: s.versus.length + '/' + COMPARE_LIMIT }) }}</small></header>
      <UInput v-if="b.candidates.length > 6" v-model="search" class="cp__search" :placeholder="t('quality.searchAccount')" :aria-label="t('quality.searchAccount')" clearable><template #icon><Search :size="14" /></template></UInput>
      <div class="cp__list">
        <button v-for="x in list" :key="x.id" type="button" role="checkbox" :aria-checked="s.versus.includes(x.id)" :disabled="!s.versus.includes(x.id) && full" @click="b.toggleVersus(x.id)">
          <span class="cp__box"><Check v-if="s.versus.includes(x.id)" :size="12" :stroke-width="3" /></span>
          <ArtThumb :run="x.run" :label="x.name" />
          <span class="cp__name"><span><b :title="x.name">{{ x.name }}</b><em v-if="x.id === s.account">{{ t('quality.currentAccount') }}</em></span><small>{{ x.run ? summaryOf(x.run).label : t('quality.untested') }}</small></span>
        </button>
        <p v-if="!list.length">{{ t('quality.noAccount') }}</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.cp { position: relative; }
.cp__panel { position: absolute; z-index: 20; top: calc(100% + 6px); right: 0; width: 320px; padding: 6px; border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface); box-shadow: var(--shadow-2); }
header { display: flex; align-items: center; justify-content: space-between; padding: 6px 8px 8px; } header b { font-weight: 650; } small { color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; } small.is-full { color: var(--warn); }
.cp__search { margin: 0 4px 6px; } .cp__list { display: grid; gap: 2px; max-height: 330px; overflow: auto; } .cp__list p { padding: 20px 0; color: var(--text-3); text-align: center; }
.cp__list button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 6px 8px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; } .cp__list button:hover:enabled { background: var(--surface-hover); } .cp__list button:disabled { opacity: .5; cursor: not-allowed; }
.cp__box { flex: none; display: grid; place-items: center; width: 16px; height: 16px; border: 1.5px solid var(--line-strong); border-radius: 5px; background: var(--surface); color: var(--accent-contrast); } [aria-checked=true] > .cp__box { border-color: var(--accent); background: var(--accent); }
.cp__name { flex: 1; display: grid; min-width: 0; } .cp__name > span { display: flex; align-items: center; gap: 8px; min-width: 0; } .cp__name b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; } em { flex: none; color: var(--accent-text); font-size: var(--text-sm); font-style: normal; }
</style>
