<script setup lang="ts">
/**
 * 弹窗里的设置行分组：与系统设置同一种表单外观（SettingRow：左侧名称 + 一行说明，右侧控件，行高统一、行间分隔线）。
 * 用于弹窗里的「配置类」字段（数量、开关、下拉、短文本）；需要整行宽度的「录入类」字段（凭据、长文本、多行粘贴）
 * 放在 SettingRow 的 below 插槽，或在分组外用标签在上的 UField。
 * title / description 是分组标题；bleed 时左右抵消弹窗正文的内边距，让分隔线贴满弹窗宽度（普通弹窗默认开启，
 * 左侧导航弹窗的右栏已无内边距时传 :bleed="false"）。
 */
withDefaults(defineProps<{ title?: string, description?: string, bleed?: boolean }>(), { bleed: true })
</script>

<template>
  <section class="sl" :class="{ 'is-bleed': bleed }">
    <header v-if="title" class="sl__head">
      <h4>{{ title }}</h4>
      <p v-if="description">{{ description }}</p>
      <span class="sl__actions"><slot name="actions" /></span>
    </header>
    <div class="sl__rows"><slot /></div>
  </section>
</template>

<style scoped>
.sl.is-bleed { margin-inline: calc(var(--space-4) * -1); }
.sl + .sl { margin-top: var(--space-2); border-top: 1px solid var(--line); }
.sl__head { display: flex; align-items: baseline; gap: var(--space-3); padding: var(--space-3) var(--pad-card) var(--space-1); }
.sl__head h4 { margin: 0; font-size: var(--fs-section); font-weight: 650; color: var(--text); white-space: nowrap; }
.sl__head p { margin: 0; font-size: var(--fs-hint); color: var(--text-3); }
.sl__actions { margin-left: auto; display: inline-flex; gap: var(--space-2); }
.sl__rows > :deep(.sr) { border-top: 1px solid var(--line); }
.sl__rows > :deep(.sr:first-child) { border-top: 0; }
</style>
