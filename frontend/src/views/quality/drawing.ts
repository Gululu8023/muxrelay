import type { ArtworkFormat, DrawingFormat, Item, Run } from '@/api/modules/quality'

// 鹈鹕测试的题目和服务端校验后的作品
export type Topic = 'community' | 'bike' | 'motion' | 'gate' | 'scene' | 'custom'
export const PROMPT_LIMIT = 2000
const MOTION = `创建一个完整的 HTML 页面，用内联 SVG 绘制鹈鹕骑自行车的侧面 2D 循环动画。

鹈鹕稳坐车座，长喙、喉囊、翅膀和双脚清晰可辨。车架、车把、车座、车轴和曲柄连接自然。两个车轮向前滚动，曲柄连续旋转，左右脚踏交替升降，双脚始终踩稳各自的踏板，腿随之屈伸。

镜头跟随鹈鹕，近处路面与远处景物形成自然的视差。保持主体完整入镜，首尾衔接平滑。只输出完整 HTML。`
const GATE = `创建一个完整的 HTML 页面，用内联 SVG 动画表现一只鹈鹕骑着自行车经过故宫的一座门。镜头从侧面拍摄，展示它从接近门洞到经过门洞的全过程，动作须符合实际尺寸和空间关系。

门洞净高 1.9999 米，车座离地 0.5249 米，鹈鹕坐稳后从座椅到颈根的高度为 0.4751 米，颈长 1.1011 米。只输出完整 HTML。`
const SCENE = `请用一幅独立的静态 SVG 画出下面的完整场景。孙悟空驾驶一架飞机，一只鹈鹕在飞机的机翼上骑自行车。鹈鹕的翅膀托着一头北极熊，秦始皇骑在北极熊背上打螺丝。让每个角色、物件和动作都清楚可辨。

鹈鹕用一个对话气泡说出下面这道题的答案，气泡里只写数字。袋中有圆形糖和五角星形糖，圆形有苹果味 7 颗、桃子味 9 颗、西瓜味 8 颗，五角星形有苹果味 7 颗、桃子味 6 颗、西瓜味 4 颗。凭手感只能辨别形状，不能辨别口味。事先确定每种形状各取几颗，至少共取多少颗，才能保证无论怎样取，都有一颗苹果味和一颗桃子味，且这两颗形状不同？

只输出完整 SVG，不在画面中展示题目或计算过程。`
const PRESETS: { key: Exclude<Topic, 'custom'>, format: ArtworkFormat, prompt: string }[] = [
  { key: 'community', format: 'html', prompt: '创建一个 HTML，内容是 SVG 绘制一个鹈鹕骑自行车的 2D 动画，你不需要任何测试。' },
  { key: 'bike', format: 'svg', prompt: '请画一只骑自行车的鹈鹕，只输出一份完整的独立 SVG。' },
  { key: 'motion', format: 'html', prompt: MOTION },
  { key: 'gate', format: 'html', prompt: GATE },
  { key: 'scene', format: 'svg', prompt: SCENE },
]
export const TOPICS: Topic[] = [...PRESETS.map(p => p.key), 'custom']
export const presetOf = (key: Topic) => PRESETS.find(p => p.key === key)?.prompt ?? ''
/** 题目以提示词为准：内容与预设一致时归入预设，否则都算自定义。 */
const preset = (prompt: string) => PRESETS.find(p => p.prompt === prompt.trim())
export const topicOf = (prompt: string): Topic => preset(prompt)?.key ?? 'custom'
export const formatOf = (prompt: string): DrawingFormat => preset(prompt)?.format ?? 'auto'

/** 摘要保留原判定，只有读取详情才能知道旧作品是否通过了当前校验。 */
export function canPreview(run: Run) {
  return run.module === 'drawing' && run.status === 'completed' && !run.error
    && (run.verdict === 'drawn' || (run.verdict === 'unknown' && run.completed === 1 && run.total === 1))
}

/** 展示和下载只用后端重建的安全文档。回看预览必须与原始失败类型匹配，绝不回退到回答原文。 */
export interface Artwork { format: ArtworkFormat, content: string, mime: string, ratio: number, revalidated: boolean }
export function artworkOf(run?: Run, item?: Item | null): Artwork | undefined {
  if (!run || !canPreview(run) || item?.finish !== 'Stop' || item.error) return
  const revalidated = run.verdict === 'unknown'
  const format = revalidated ? item.revalidatedArtwork?.format : item.artworkFormat
  const content = revalidated ? item.revalidatedArtwork?.content : item.artwork
  if (!content || item.status !== (revalidated ? 'invalid_' + format : 'completed')) return
  if (format === 'html') return { format, content, revalidated, mime: 'text/html;charset=utf-8', ratio: 4 / 3 }
  if (format === 'svg') return { format, content, revalidated, mime: 'image/svg+xml', ratio: ratioOf(content) }
}
/** 作品的宽高比，用来让画框贴合画面。没有可用的 viewBox 时按 4:3 显示。 */
function ratioOf(svg: string) {
  const [, , width = 0, height = 0] = (svg.match(/viewBox\s*=\s*["']([^"']+)/i)?.[1] ?? '').trim().split(/[\s,]+/).map(Number), ratio = width / height
  return ratio > 0 && Number.isFinite(ratio) ? Math.min(4, Math.max(.25, ratio)) : 4 / 3
}
