import { computed } from 'vue'
import type { PrivacyRule, PrivacyStep } from '@/api/modules/privacy'
import { t } from '@/i18n'

export const presets = computed<{ key: string, name: string, steps: Partial<PrivacyStep>[] }[]>(() => ([
  {
    key: 'workspace',
    name: t('console.privacy.workspacePreset'),
    steps: [
      // 只改写附加元数据中的路径，正文路径供本地工具执行使用
      {
        scope: 'turn_metadata',
        selector: '$.workspaces',
        action: 'rename_key',
        pattern: String.raw`(?i)^((?:[a-z]:)?[/\\](?:home|users)[/\\])[^/\\]+`,
        replacement: `\${1}user`,
      },
      {
        scope: 'turn_metadata',
        selector: '$.workspaces.*.associated_remote_urls.*',
        action: 'regex_replace',
        pattern: String.raw`(?i)^((?:(?:https?|ssh|git)://[^/?#]+/|[^/@:\s]+@[^/:\s]+:))[^/?#]+/([^/?#]+)(/?)$`,
        replacement: `\${1}alex/\${2}\${3}`,
      },
    ],
  },
]))

export function createPreset(key: string): PrivacyRule {
  const preset = presets.value.find(item => item.key === key)!
  return { id: crypto.randomUUID(), name: preset.name, enabled: false, steps: preset.steps.map(step => ({
    scope: 'request_body', selector: '$', action: 'regex_replace', pattern: null, replacement: '', value: null, replaceAll: true, caseInsensitive: false, multiLine: false, ...step,
  })) }
}
