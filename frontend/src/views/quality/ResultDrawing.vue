<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { Bird, Code, Copy, Download, Image, LoaderCircle, X } from '@lucide/vue'
import { quality, type Item, type Run } from '@/api/modules/quality'
import { useToast } from '@/composables/useToast'
import { t } from '@/i18n'
import { UButton, UDialog, UEmpty, UIconButton } from '@/ui'
import ArtFrame from './ArtFrame.vue'
import { artworkOf, canPreview, topicOf, type Artwork } from './drawing'
import { errorText, isActive, neverSent, secondsOf, summaryOf, type Sheet } from './present'
import { useCopy } from './useCopy'

/** 作品不自动评分，由用户比较。传入 works 时并排显示用户选择的账号，提示词都与当前题目相同。单幅时账号与推理强度已在卡片标题中，不再重复。 */
interface Work { id: string, name: string, run?: Run }
const props = defineProps<{ sheet: Sheet, name: string, works?: Work[], others?: boolean }>()
const emit = defineEmits<{ select: [account: string], compare: [], remove: [account: string] }>()
const { push } = useToast(), { copy } = useCopy(), code = ref(false)
// 只监听作品编号和终态，读取失败后由用户重试。切换题目或移除账号时废弃对应响应。
// null 表示读取失败。取消时可能尚未发题，此时详情成功返回但没有 item。
const loaded = reactive<Record<string, Item | null | undefined>>({})
const visible = computed(() => props.works?.flatMap(w => w.run && !isActive(w.run) ? [w.run] : []) ?? [])
const retry = ref('')
watch([() => visible.value.map(r => r.id).join(), retry], (_, __, cleanup) => {
  const controller = new AbortController()
  cleanup(() => controller.abort())
  const selected = new Set(visible.value.map(r => r.id))
  for (const id of Object.keys(loaded)) if (!selected.has(id)) delete loaded[id]
  for (const run of visible.value) {
    if (run.id in loaded) continue
    void quality.detail(run.taskId, run.id, controller.signal).then((task) => {
      if (controller.signal.aborted) return
      loaded[run.id] = task.runId === run.id ? task.items[0] ?? (canPreview(run) ? null : undefined) : null
    }, () => { if (!controller.signal.aborted) loaded[run.id] = null })
  }
}, { immediate: true })
function reload(id: string) { delete loaded[id]; retry.value = retry.value === id ? '' : id }
const details = ref(false)
const requestText = computed(() => {
  const item = props.sheet.items[0]
  if (item?.request) return JSON.stringify(item.request, null, 2)
  return t(neverSent(item) ? 'quality.errorUnsent' : 'quality.noRequestBody')
})
// 只省略尝试记录中未知的元数据，保留已捕获请求体的原始字段。
const attemptText = computed(() => {
  const known = (value: object) => Object.fromEntries(Object.entries(value).filter(([, v]) => v != null))
  const attempts = props.sheet.items[0]?.attempts.map(a => known({ ...a, error: a.error && known(a.error) })) ?? []
  return JSON.stringify(attempts, null, 2)
})
watch(() => props.sheet.run?.id, () => { code.value = false; details.value = false })
function aboutOf(run: Run | undefined, item: Item | null | undefined, art: Artwork | undefined, effort: boolean) {
  if (!run) return t('quality.untested')
  if (art) return [
    art.format.toUpperCase(),
    art.revalidated ? t('quality.revalidated') : '',
    effort && run.effort ? t('quality.effortOf', { effort: run.effort }) : '',
    t('quality.drawTime', { time: secondsOf(item ?? undefined) }),
  ].filter(Boolean).join(' · ')
  if (item?.status === 'invalid_svg') return t('quality.invalidSvg')
  if (item?.status === 'invalid_html') return t('quality.invalidHtml')
  if (item?.status === 'invalid_artwork') return t('quality.invalidArtwork')
  if (item?.status === 'wrong_format') return t('quality.wrongFormat')
  if (item?.status === 'truncated') return t('quality.cellCut')
  // 只有上一次请求失败才会等待重试，需同时说明原因，避免看起来像在等待模型回答。
  if (item?.status === 'waiting') return [t('quality.cellHold'), item.error ? errorText(item.error, item) : ''].filter(Boolean).join(' · ')
  if (item?.status === 'unscorable') return t('quality.noWork')
  if (item === undefined && canPreview(run)) return t('quality.loading')
  if (item?.error) return [errorText(item.error, item), item.answer ? t('quality.partialReply') : ''].filter(Boolean).join(' · ')
  return run.status === 'running' ? t('quality.drawingNow') : summaryOf(run).label
}
const list = computed(() => (props.works ?? [{ id: '', name: props.name, run: props.sheet.run }]).map((w) => {
  const item = props.works ? w.run && loaded[w.run.id] : props.sheet.items[0]
  const art = artworkOf(w.run, item)
  const failed = item === null || (!!item && w.run?.verdict === 'drawn' && !art)
  const loading = props.works && w.run && !isActive(w.run) && !(w.run.id in loaded)
  const about = failed ? t('quality.readFailed') : loading ? t('quality.loading') : aboutOf(w.run, item, art, !!props.works)
  return { ...w, art, busy: w.run?.status === 'running', failed, about, reply: item?.answer ?? '' }
}))
const current = computed(() => props.works ? undefined : list.value[0]!), source = computed(() => current.value?.reply ?? '')
const empty = computed(() => props.sheet.run ? undefined : props.sheet.questions[0]?.prompt ? { title: t('quality.untestedLong'), hint: t('quality.drawEmpty') } : { title: t('quality.promptEmpty'), hint: t('quality.promptEmptyHint') })
function download() {
  const art = current.value?.art
  if (!art) { push(t('quality.downloadFailed'), 'danger'); return }
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob([art.content], { type: art.mime }))
  link.download = `${t('quality.topic.' + topicOf(props.sheet.questions[0]?.prompt ?? ''))}-${props.name}.${art.format}`
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 1000)
}
</script>

<template>
  <div class="rd" :class="{ 'is-single': current }" :style="{ '--cols': list.length < 2 ? 1 : list.length < 5 ? 2 : 3 }">
    <div v-if="current && !source" class="rd__blank">
      <UEmpty v-if="empty" :title="empty.title" :hint="empty.hint"><template #icon><Bird :size="22" /></template><template v-if="others" #action><UButton size="sm" @click="emit('compare')">{{ t('quality.viewOthers') }}</UButton></template></UEmpty>
      <template v-else><LoaderCircle v-if="current.busy" :size="22" />{{ current.about }}<UButton v-if="sheet.questions[0]?.system" size="sm" variant="ghost" @click="details = true">{{ t('quality.drawEvidence') }}</UButton></template>
    </div>
    <figure v-for="w in list" v-else :key="w.id" class="rd__work">
      <pre v-if="current && (code || !w.art)">{{ source }}</pre>
      <component :is="current ? 'div' : 'button'" v-else class="rd__mat" :type="current ? undefined : 'button'" :title="current ? undefined : t('quality.enlarge')" :aria-label="current ? undefined : t('quality.enlargeOf', { name: w.name })" @click="!current && emit('select', w.id)"><ArtFrame v-if="w.art" class="rd__art" :style="{ '--ratio': w.art.ratio }" :art="w.art" :scrollable="!!current" :label="t('quality.workOf', { name: w.name })" /><template v-else><LoaderCircle v-if="w.busy" :size="22" />{{ w.about }}</template></component>
      <UIconButton v-if="!current" class="rd__drop" size="sm" :label="t('quality.compareRemove', { name: w.name })" @click="emit('remove', w.id)"><X :size="14" /></UIconButton>
      <figcaption :class="{ 'is-long': w.art?.revalidated || (current && !w.art) }">
        <b v-if="!current" :title="w.name">{{ w.name }}</b><small v-if="w.art || current">{{ w.about }}</small>
        <UButton v-if="!current && w.failed && w.run" size="sm" variant="ghost" @click="reload(w.run!.id)">{{ t('console.retry') }}</UButton>
        <span v-if="current"><UButton size="sm" variant="ghost" @click="details = true">{{ t('quality.drawEvidence') }}</UButton><UButton v-if="w.art" size="sm" variant="ghost" @click="code = !code"><component :is="code ? Image : Code" :size="14" />{{ t(code ? 'quality.backToWork' : 'quality.viewSource') }}</UButton><UButton size="sm" variant="ghost" @click="copy(source, 'quality.sourceCopied')"><Copy :size="13" />{{ t('quality.copy') }}</UButton><UButton v-if="w.art" size="sm" variant="ghost" :title="t('quality.downloadHint', { format: w.art.format.toUpperCase() })" @click="download"><Download :size="14" />{{ t('quality.download') }}</UButton></span>
      </figcaption>
    </figure>
    <UDialog v-if="details && current" open size="lg" :title="t('quality.drawEvidence')" @close="details = false">
      <h4>{{ t('quality.drawSystem') }}</h4><pre>{{ sheet.questions[0]?.system || '—' }}</pre>
      <h4>{{ t('quality.question') }}</h4><pre>{{ sheet.questions[0]?.prompt }}</pre>
      <h4>{{ t('quality.drawRequest') }}</h4><pre>{{ requestText }}</pre>
      <h4>{{ t('quality.drawAttempts') }}</h4><pre>{{ attemptText }}</pre>
      <template #footer>
        <UButton v-if="sheet.items[0]?.request" size="sm" @click="copy(JSON.stringify(sheet.items[0].request, null, 2), 'quality.requestCopied')">{{ t('quality.copyRequest') }}</UButton>
        <UButton size="sm" @click="details = false">{{ t('console.close') }}</UButton>
      </template>
    </UDialog>
  </div>
</template>

<style scoped>
.rd { display: grid; grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); grid-auto-rows: minmax(240px, 1fr); gap: var(--space-3); padding: 0 var(--edge, var(--space-5)) var(--edge, var(--space-5)); } .rd.is-single { grid-template: minmax(240px, 1fr) / minmax(0, 1fr); }
.rd__work { position: relative; display: flex; flex-direction: column; min-width: 0; min-height: 0; margin: 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius-md); background: none; color: var(--text); font: inherit; overflow: hidden; }
button.rd__mat { width: 100%; border: 0; font: inherit; cursor: zoom-in; } .rd__work:has(> button.rd__mat:hover) { border-color: var(--line-strong); } .rd__drop { position: absolute; top: 8px; right: 8px; background: var(--surface); box-shadow: 0 0 0 1px var(--line); }
/* 没有作品时用虚线框占住作品的位置，检测前后不会移动 */
.rd__blank { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; border: 1px dashed var(--line-strong); border-radius: var(--radius-md); color: var(--text-2); }
/* 画框按作品比例收紧，四周露出主题底色，不再出现生硬的白边 */
.rd__mat { container-type: size; flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; min-height: 0; padding: 12px; background: var(--surface-2); color: var(--text-2); } .is-single .rd__mat { padding: var(--space-4); } .rd__mat > svg, .rd__blank > svg { animation: spin 1.1s linear infinite; }
.rd__art { flex: none; width: min(100cqw, 100cqh * var(--ratio)); aspect-ratio: var(--ratio); border-radius: var(--radius-sm); box-shadow: var(--shadow-1), 0 0 0 1px var(--line); }
pre { flex: 1; min-height: 0; margin: 0; padding: var(--space-3) 14px; background: var(--surface-2); font-family: var(--font-mono); font-size: var(--text-sm); line-height: 1.65; white-space: pre-wrap; overflow-wrap: anywhere; overflow: auto; }
figcaption { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 9px 14px; border-top: 1px solid var(--line); } .is-single figcaption { min-height: 44px; padding: 0 6px 0 14px; } figcaption b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; } figcaption small { flex: none; color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; } figcaption > span { display: flex; gap: 2px; margin-left: auto; }
figcaption.is-long { flex-wrap: wrap; row-gap: 4px; } figcaption.is-long small { flex: 0 1 auto; min-width: 0; }
@keyframes spin { to { transform: rotate(1turn); } } @media (prefers-reduced-motion: reduce) { .rd__mat > svg, .rd__blank > svg { animation: none; } }
</style>
