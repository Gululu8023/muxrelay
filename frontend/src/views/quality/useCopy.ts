import { useToast } from '@/composables/useToast'
import { t } from '@/i18n'
import type { Row } from './present'

export function useCopy() {
  const { push } = useToast()
  const copy = (text: string, done: string) => void navigator.clipboard.writeText(text).then(() => push(t(done), 'success'), () => push(t('quality.copyFailed'), 'danger'))
  // 只复制出站时记录的脱敏内容。题目不能还原各平台的实际协议和隐私处理。
  function copyRequest(row: Row) {
    if (row.item?.request) copy(JSON.stringify(row.item.request, null, 2), 'quality.requestCopied')
  }
  return { copy, copyRequest }
}
