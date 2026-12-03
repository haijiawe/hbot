/**
 * 功能包配置的本地校验：与后端 `bot_feature_set` / `bot_feature_default_set` 的
 * “必须是 JSON 对象”拒绝条件一致。解析失败不发命令，错误留在本地。
 */
export function parseFeatureConfig(text: string): Record<string, unknown> {
  const parsed: unknown = JSON.parse(text)
  if (parsed === null || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('配置必须是 JSON 对象，例如 {"pointsPerDay": 3}')
  }
  return parsed as Record<string, unknown>
}
