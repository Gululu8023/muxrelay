<script setup lang="ts">
/**
 * 弹窗表单的分组：小标题 + 可选的共同提示（如「额度类留空或 0 表示不限」只在这里写一次），下面是该组字段。
 * 创建、编辑弹窗按意义分组（基本信息 / 额度与限制 / 范围），让用户知道自己在填什么、哪些可以跳过。
 * 间距约定：组件只画相邻分区间的分割线及线下间距；分区之间（以及分区与提示条等）的距离由外层容器的
 * grid gap（var(--space-5)）提供。外层不能是普通块级排列，否则分割线会紧贴上一分区。
 */
defineProps<{ title: string, note?: string }>()
</script>

<template>
  <section class="u-fs">
    <header><h4>{{ title }}</h4><p v-if="note">{{ note }}</p></header>
    <slot />
  </section>
</template>

<style scoped>
.u-fs { display: grid; gap: var(--space-3); }
.u-fs + .u-fs { padding-top: var(--space-4); border-top: 1px solid var(--line); }
header { display: flex; align-items: baseline; gap: var(--space-2); }
h4 { margin: 0; font-size: var(--fs-section); font-weight: var(--fw-title); color: var(--text); }
p { margin: 0; font-size: var(--fs-hint); color: var(--text-3); }
</style>
