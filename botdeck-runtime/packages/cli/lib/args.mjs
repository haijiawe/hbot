/**
 * 轻量参数解析，避免给 CLI 增加依赖。
 */
export function parseArgs(argv = []) {
  const flags = {}
  const positionals = []
  for (let index = 0; index < argv.length; index += 1) {
    const arg = String(argv[index] || '')
    if (!arg.startsWith('--')) {
      positionals.push(arg)
      continue
    }
    const body = arg.slice(2)
    const equal = body.indexOf('=')
    if (equal >= 0) {
      flags[body.slice(0, equal)] = body.slice(equal + 1)
      continue
    }
    const next = argv[index + 1]
    if (next && !String(next).startsWith('--')) {
      flags[body] = String(next)
      index += 1
    } else {
      flags[body] = true
    }
  }
  return { flags, positionals }
}
