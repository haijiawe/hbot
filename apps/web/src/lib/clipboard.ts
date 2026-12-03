/**
 * 复制文本到系统剪贴板。
 *
 * 优先 `navigator.clipboard`；在非安全上下文（旧 WebView / http 局域网）里退回
 * `textarea + execCommand('copy')`，两个都失败才抛错。调用方负责把错误显示出来，
 * 不静默假装复制成功。
 */
export async function copyText(text: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text)
    return
  }

  const textarea = document.createElement('textarea')
  textarea.value = text
  textarea.setAttribute('readonly', '')
  textarea.style.position = 'fixed'
  textarea.style.opacity = '0'
  document.body.appendChild(textarea)
  textarea.select()
  try {
    if (!document.execCommand('copy')) throw new Error('浏览器拒绝了复制命令')
  } finally {
    textarea.remove()
  }
}
