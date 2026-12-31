<script setup lang="ts">
import { ref, watch } from 'vue'
import { quality, type Run } from '@/api/modules/quality'
import { t } from '@/i18n'
import ArtFrame from './ArtFrame.vue'
import { artworkOf, canPreview, type Artwork } from './drawing'

/** 作品缩略图。检测摘要不含回答，显示时按需读取一次，读取失败只留空框，不影响所在列表。 */
const props = defineProps<{ run?: Run, label: string }>()
const art = ref<Artwork>()
watch(() => props.run && canPreview(props.run) ? props.run.id : '', async (id, _, cleanup) => {
  art.value = undefined
  if (!id) return
  const controller = new AbortController()
  cleanup(() => controller.abort())
  const item = await quality.detail(props.run!.taskId, id, controller.signal).then(task => task.runId === id ? task.items[0] : undefined, () => undefined)
  if (!controller.signal.aborted && props.run?.id === id) art.value = artworkOf(props.run, item)
}, { immediate: true })
</script>

<template><span v-if="!art" class="at" /><ArtFrame v-else class="at" :art="art" :label="art.revalidated ? label + ' · ' + t('quality.revalidated') : label" /></template>

<style scoped>
.at { flex: none; display: block; width: 54px; height: 38px; border-radius: 4px; background: var(--surface-2); box-shadow: 0 0 0 1px var(--line); }
</style>
