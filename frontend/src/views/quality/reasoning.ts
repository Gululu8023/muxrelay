import { ArrowDownAZ, Binary, Blend, Calculator, CalendarDays, CaseSensitive, CodeXml, Divide, ListOrdered, Superscript, Users } from '@lucide/vue'
import type { Question } from '@/api/modules/quality'

const KINDS: Record<string, object> = {
  mul: Calculator, letters: CaseSensitive, listops: ListOrdered, modpow: Superscript, crt: Divide, code: CodeXml,
  knights: Users, dates: CalendarDays, inclusion: Blend, sorting: ArrowDownAZ, base: Binary,
}
const kindOf = (question: Question) => question.id.split('-')[0]!
export const kindIcon = (question: Question) => KINDS[kindOf(question)] ?? Calculator

/** text 为说明文字，data 为代码、字符串和单词表，steps 为逐条的操作或陈述。 */
export interface Block { type: 'text' | 'data' | 'steps', lines: string[] }
/** 按服务端固定的出题格式拆分题目，只影响排版，不增删内容。认不出的格式全部按说明文字显示。 */
export function blocksOf(question: Question): Block[] {
  // 最后一段是统一的答题格式要求，不显示
  const { prompt } = question, end = prompt.lastIndexOf('\n\n'), body = end > 0 ? prompt.slice(0, end) : prompt
  const kind = kindOf(question), blocks: Block[] = []
  let fenced = false
  body.split('\n').forEach((line, index) => {
    if (line.startsWith('```')) { fenced = !fenced; return }
    const type = fenced || (index > 0 && (kind === 'letters' || kind === 'sorting')) ? 'data'
      : (kind === 'listops' && /^\d+\. /.test(line)) || (kind === 'knights' && /^\w+ 说：/.test(line)) ? 'steps' : 'text'
    const last = blocks.at(-1)
    if (last?.type === type) last.lines.push(line)
    else blocks.push({ type, lines: [line] })
  })
  return blocks
}
