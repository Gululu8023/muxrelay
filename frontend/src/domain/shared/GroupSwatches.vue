<script setup lang="ts">
import { computed } from 'vue'

/**
 * 分组的统一呈现，颜色取分组管理里设置的任意色：
 *  - 默认：色块，悬停显示名称（账号这类一行常有 3~4 个分组的列表）
 *  - labeled：色点 + 名称（密钥这类通常只绑 1~2 个分组、需要直接读出名字的列表）；
 *    超过 maxLabeled 个时退化成色块，避免撑宽列
 * 色块按分组保存的颜色（含透明度）原样显示，与分组编辑里的预览一致；
 * 不再与表面色混合，否则带透明度的颜色会被二次稀释，在隔行底色上几乎看不见。
 * 内描边保证浅色或半透明色块在任意行底色上仍有边界。
 */
const props = withDefaults(defineProps<{
  groups: { name: string, color: string }[]
  labeled?: boolean
  maxLabeled?: number
}>(), { maxLabeled: 2 })
const showLabels = computed(() => props.labeled && props.groups.length <= props.maxLabeled)
</script>

<template>
  <span class="gs" :class="{ 'is-labeled': showLabels }">
    <template v-if="showLabels">
      <span v-for="g in groups" :key="g.name" class="gs__item">
        <i class="gs__dot" :style="{ '--g': g.color }" />{{ g.name }}
      </span>
    </template>
    <i v-for="g in groups" v-else :key="g.name" class="gs__swatch" :style="{ '--g': g.color }" :title="g.name" role="img" :aria-label="g.name" />
  </span>
</template>

<style scoped>
.gs { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; vertical-align: middle; }
.gs.is-labeled { gap: 12px; }
.gs__swatch { flex: none; width: 16px; height: 16px; border-radius: 5px; background: var(--g); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 8%); cursor: pointer; }
.gs__item { display: inline-flex; align-items: center; gap: 6px; min-width: 0; font-size: var(--text-sm); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.gs__dot { flex: none; width: 10px; height: 10px; border-radius: 3px; background: var(--g); box-shadow: inset 0 0 0 1px rgb(0 0 0 / 8%); }
</style>
