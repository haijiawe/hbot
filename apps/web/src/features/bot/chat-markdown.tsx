/**
 * 聊天消息的 Markdown 渲染。
 *
 * 用 `react-markdown` + GFM（表格、任务列表、删除线），默认不解析原始 HTML —
 * 模型输出里的 `<script>` 会按文本显示，不会执行。链接统一新窗口打开并带
 * `noopener`；图片不带 Referer，避免把本地会话地址泄露给第三方图床。
 */

import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'

export function ChatMarkdown({ content }: { content: string }) {
  return (
    <div className="bd-chat-markdown">
      <Markdown
        remarkPlugins={[remarkGfm]}
        components={{
          a({ href, children }) {
            return (
              <a href={href} target="_blank" rel="noreferrer noopener">
                {children}
              </a>
            )
          },
          img({ src, alt }) {
            return <img src={src} alt={alt ?? ''} loading="lazy" referrerPolicy="no-referrer" />
          },
        }}
      >
        {content}
      </Markdown>
    </div>
  )
}
