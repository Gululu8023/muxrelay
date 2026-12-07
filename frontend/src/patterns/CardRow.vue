<script setup lang="ts">
/**
 * 卡片行：同一行并排的卡片等高，全站统一用它，不再各页自写 grid。
 *  - cols：CSS grid-template-columns，缺省等分
 *  - scroll：行内展开区用，限制最大高度，超出的卡片正文在卡内滚动
 *  - follow：最后一张卡片「跟随」其余卡片的高度（自身内容不参与行高计算，超出时卡内滚动）。
 *    用于数据长度不定的卡片（热点诊断随维度切换行数不同），行高由前面的卡片决定，切换维度时不跳动。
 *  - cap：数据驱动长度的卡片行用，卡片最大高度 --card-cap（默认 480px），
 *    超出时只有卡内正文滚动，表头吸顶；不会因为某张卡内容多就把同行另一张撑出大片空白
 * 样式合同写在 styles/utilities.css 的 .card-row。
 */
defineProps<{ cols?: string, scroll?: boolean, cap?: boolean, follow?: boolean }>()
</script>

<template>
  <div class="card-row" :class="{ 'card-row--scroll': scroll, 'card-row--cap': cap, 'card-row--follow': follow }" :style="cols ? { '--cols': cols } : undefined"><slot /></div>
</template>
