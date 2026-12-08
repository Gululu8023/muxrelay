<script setup lang="ts">
/**
 * 品牌标志（MuxRelay · 透传网关）：左右两道括号表示网关边界，一条横线贯穿其中，表示请求原样穿过网关。
 * 底块 #27877F 与界面默认主色 #2a9087 同色相，图形为近白 #F4FAF8；
 * 均为固定色，不随主题强调色变化，保持品牌识别一致。
 * 更换品牌时改这个组件、brand.ts，并同步 public/favicon.svg（浏览器图标与 README 共用的独立 SVG）。
 */
withDefaults(defineProps<{ size?: number }>(), { size: 32 })
</script>

<template>
  <svg class="bl" :width="size" :height="size" viewBox="0 0 64 64" fill="none" aria-hidden="true">
    <rect width="64" height="64" rx="14" fill="#27877F" />
    <path d="M25 16H21A5 5 0 0 0 16 21V43A5 5 0 0 0 21 48H25M39 16H43A5 5 0 0 1 48 21V43A5 5 0 0 1 43 48H39M11 32H53" stroke="#F4FAF8" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" />
  </svg>
</template>

<style scoped>
/* 圆角与底块 rx=14/64 一致，阴影只用于浮起感 */
.bl { flex: none; display: block; border-radius: 21.875%; box-shadow: 0 4px 12px -4px rgb(15 46 43 / 0.45); }
</style>
