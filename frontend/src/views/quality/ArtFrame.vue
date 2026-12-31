<script setup lang="ts">
import { ref, watch } from 'vue'
import type { Artwork } from './drawing'

/** 独立 SVG 只走图片解码。完整网页使用无权限沙箱和独立 URL，不能与管理端共享 DOM 或同源权限。 */
const props = defineProps<{ art: Artwork, label: string, scrollable?: boolean }>()
const source = ref('')
watch([() => props.art.content, () => props.art.mime], ([content, type], _, cleanup) => {
  const url = URL.createObjectURL(new Blob([content], { type }))
  source.value = url
  cleanup(() => URL.revokeObjectURL(url))
}, { immediate: true, flush: 'sync' })
// 所有页面均使用同一视口，缩略图和多账号对比按画框缩放，避免窄屏裁掉固定尺寸的作品。
const frame = ref<HTMLElement>(), scale = ref(0)
watch(frame, (el, _, cleanup) => {
  if (!el) return
  const observer = new ResizeObserver(([entry]) => {
    if (entry) scale.value = Math.min(entry.contentRect.width / 1024, entry.contentRect.height / 768)
  })
  observer.observe(el)
  cleanup(() => observer.disconnect())
})
</script>

<template>
  <!-- 单幅允许滚动查看超出视口的画面，缩略图和对比图把点击交给外层按钮。 -->
  <span v-if="art.format === 'html'" ref="frame" class="af" :class="{ 'is-scrollable': scrollable }" :style="{ '--scale': scale }">
    <iframe sandbox="" :src="source" :title="label" referrerpolicy="no-referrer" :tabindex="scrollable ? 0 : -1" loading="lazy" />
  </span>
  <img v-else class="af" :src="source" :alt="label" referrerpolicy="no-referrer" loading="lazy" />
</template>

<style scoped>
.af { display: block; position: relative; overflow: hidden; object-fit: contain; background: #fff; pointer-events: none; }
.af.is-scrollable { pointer-events: auto; }
iframe { display: block; position: absolute; top: 50%; left: 50%; width: 1024px; height: 768px; border: 0; transform: translate(-50%, -50%) scale(var(--scale)); }
</style>
