/**
 * 品牌信息的唯一来源。侧栏、登录页、Key 持有者端、页面标题都从这里取，
 * 将来改名需修改此文件、BrandLogo.vue 和 public/favicon.svg。
 */
export const BRAND = {
  /** 界面显示名 */
  name: 'MuxRelay',
  /** 仓库、包名、命令行使用的项目名 */
  slug: 'muxrelay',
  /** 与发行清单或 MUXRELAY_VERSION 一致的构建版本。 */
  version: `v${__MUXRELAY_VERSION__}`,
} as const
