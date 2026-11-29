/**
 * 浏览器/桌面壳里下载一份文本。
 *
 * 设置页导指标 CSV、日志页导当前视图都走这里：文件名由调用方给（带日期或 Bot 名），
 * 内容不经过核心，也不落盘到项目里。
 */
export function downloadText(
  filename: string,
  text: string,
  mime = 'text/plain;charset=utf-8',
): void {
  const blob = new Blob([text], { type: mime })
  const url = URL.createObjectURL(blob)
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  anchor.click()
  URL.revokeObjectURL(url)
}
