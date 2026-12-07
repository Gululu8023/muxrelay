<script setup lang="ts">
import { useId } from 'vue'

/**
 * 品牌标志（MuxRelay）：上下两条折线在两侧汇入、在中间经两个节点中转（mux + relay）。
 * 底块 #1A6A63 与界面默认主色 #2a9087 同色相（175°）并压暗，衬托暖橙线条，也不会被看成主色按钮；
 * 均为固定色，不随主题强调色变化，保持品牌识别一致。
 * 更换品牌时改这个组件、brand.ts，并同步 public/favicon.svg（浏览器图标与 README 共用的独立 SVG）。
 */
withDefaults(defineProps<{ size?: number }>(), { size: 32 })
// 同一页面可能同时渲染多个标志（登录页宽窄两套，其中一个隐藏）；渐变 id 必须唯一，
// 否则引用可能落到被隐藏的实例上而失效。
const gradient = `muxrelay-${useId()}`
</script>

<template>
  <svg class="bl" :width="size" :height="size" viewBox="0 0 64 64" fill="none" aria-hidden="true">
    <defs>
      <linearGradient :id="gradient" x1="8" y1="10" x2="56" y2="54" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#E7A96B" />
        <stop offset="1" stop-color="#C97A2B" />
      </linearGradient>
    </defs>
    <rect width="64" height="64" rx="14" fill="#1A6A63" />
    <path d="M8 14L22 32L32 18L42 32L56 14M8 50L22 32L32 46L42 32L56 50M22 32H42" :stroke="`url(#${gradient})`" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round" />
    <circle cx="22" cy="32" r="4.2" :fill="`url(#${gradient})`" />
    <circle cx="42" cy="32" r="4.2" :fill="`url(#${gradient})`" />
  </svg>
</template>

<style scoped>
/* 圆角与底块 rx=14/64 一致，阴影只用于浮起感 */
.bl { flex: none; display: block; border-radius: 21.875%; box-shadow: 0 4px 12px -4px rgb(15 46 43 / 0.45); }
</style>
