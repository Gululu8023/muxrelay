import { useToast } from '@/composables/useToast'
import { t } from '@/i18n'
import { copyToClipboard } from '@/utils/clipboard'
import type { Row } from './present'

export function useCopy() {
  const { push } = useToast()
  async function copy(text: string, done: string) {
    const copied = await copyToClipboard(text)
    push(t(copied ? done : 'quality.copyFailed'), copied ? 'success' : 'danger')
  }
  // 只复制出站时记录的脱敏内容。题目不能还原各平台的实际协议和隐私处理。
  function copyRequest(row: Row) {
    if (row.item?.request) return copy(JSON.stringify(row.item.request, null, 2), 'quality.requestCopied')
  }
  return { copy, copyRequest }
}
