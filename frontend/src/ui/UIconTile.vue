<script setup lang="ts">
import type { Tone } from './types'

/**
 * 图标 + 淡底色圆角方块：全站统一的「图标标识」，不使用色点。
 * 颜色二选一：tone 取语义色（状态类：正常、异常、受限…）；hue 取预设色相（指标类，见 domain/shared/metricHue.ts，
 * 同一指标在全站固定同一色相）。hue 优先。
 * 淡底按 --tile-mix（浅色 14% / 深色 24%）与白色表面混合，比通用的 8% 淡底更浓。
 * 底色块的作用是托住线条细、颜色浅的功能图标，且必须与所在背景有明显差别：
 *   放在白卡片上用这里的彩色淡底；放在浅色面板（--surface-2、状态淡底）上时由容器把它改成白底。
 * 自带对比度的图标（品牌图形、彩色认证图标）不用图标块，直接放图形。
 */
withDefaults(defineProps<{ icon: object, tone?: Tone, hue?: 'blue' | 'cyan' | 'green' | 'orange' | 'purple' | 'red', size?: 'sm' | 'md' }>(), { tone: 'neutral', size: 'md' })
</script>

<template>
  <span class="u-tile" :class="[hue ? `is-hue tint-${hue}` : `u-tile--${tone}`, `is-${size}`]" aria-hidden="true">
    <component :is="icon" :size="size === 'sm' ? 14 : 18" :stroke-width="2.2" />
  </span>
</template>

<style scoped>
.u-tile { --t: var(--text-3); display: inline-grid; place-items: center; flex: none; border-radius: var(--radius-md); background: color-mix(in srgb, var(--t) var(--tile-mix, 14%), var(--surface)); }
.is-md { width: 32px; height: 32px; }
.is-sm { width: 24px; height: 24px; border-radius: var(--radius-sm); }
.u-tile--neutral { --t: var(--text-3); color: var(--text-2); }
.u-tile--ok { --t: var(--ok-solid); color: var(--ok); }
.u-tile--warn { --t: var(--warn-solid); color: var(--warn); }
.u-tile--danger { --t: var(--danger-solid); color: var(--danger); }
.u-tile--info { --t: var(--info-solid); color: var(--info); }
.u-tile--accent { --t: var(--accent); color: var(--accent-text); }
.u-tile.is-hue { --t: var(--tint-solid); color: var(--tint-text); }
</style>
