/**
 * 模板面：7 个可复制的 bot 模板（交接自 D:\Downloads\Mino-Bot\assets\bot-scaffold.js）。
 *
 * 本仓没有「模板清单」命令，且这是只读展示，所以按 workbench README 的约定
 * 用静态数据（与 Mino 版一致），不新增 DTO / dispatch 命令。
 * 「用它新建」置灰：保持只读，真正的新建走命令面板的「新建项目…」。
 */

const TEMPLATES = [
  { dir: '01-chat', name: 'FAQ 问答 Bot', type: 'chat', lang: 'python', entry: 'bot.py', modules: 11, port: 8200, one: '知识库优先，兜底转人工。' },
  { dir: '02-agent-task', name: '多步任务 Agent Bot', type: 'agent', lang: 'python', entry: 'bot.py', modules: 8, port: 8201, one: '计划—执行—观察—修正。' },
  { dir: '03-community', name: '社群值守 Bot', type: 'community', lang: 'python', entry: 'bot.py', modules: 9, port: 8202, one: '该不该说话 + 风控 + 限速。' },
  { dir: '04-embedded', name: '嵌入式 Bot', type: 'embedded', lang: 'python', entry: 'bot.py', modules: 9, port: 8203, one: '多租户分流 + 配额。' },
  { dir: '05-realtime-env', name: '实时环境 Bot', type: 'realtime', lang: 'python', entry: 'bot.py', modules: 7, port: 8204, one: '感知—决策—执行，限授权环境。' },
  { dir: '06-stream', name: '流式高频 Bot', type: 'stream', lang: 'python', entry: 'bot.py', modules: 8, port: 8205, one: '批量聚合 + 采样。' },
  { dir: '07-js-hello', name: 'Node 模板 Bot', type: 'chat', lang: 'node', entry: 'bot.mjs', modules: 6, port: 8206, one: '换语言不换契约。' },
]

export function TemplatesView() {
  return (
    <div className='wb-page'>
      <header className='wb-page__hd'>
        <span className='wb-eyebrow'>构建与内容 / 模板</span>
        <h1 className='wb-title'>模板</h1>
        <p className='wb-sub'>七个模板、两种语言、一套契约。新建 bot 就是复制一个最像的目录。</p>
      </header>

      <div className='wb-grid wb-grid--3'>
        {TEMPLATES.map((t) => (
          <article className='wb-card wb-card--template' key={t.dir}>
            <div className='wb-card__hd'>
              <span className='wb-card__title'>{t.dir}</span>
              <span className='wb-pill'>{t.type}</span>
              <span className='wb-card__note'>{t.lang}</span>
            </div>
            <p className='wb-sub'>{t.one}</p>
            <div className='wb-kv'><span className='wb-kv__key'>入口</span><span className='wb-kv__value'><code>{t.entry}</code></span></div>
            <div className='wb-kv'><span className='wb-kv__key'>模块</span><span className='wb-kv__value'>{t.modules}/12 已实现</span></div>
            <div className='wb-kv'><span className='wb-kv__key'>端口</span><span className='wb-kv__value'>:{t.port}</span></div>
            <button className='wb-btn' type='button' disabled>用它新建（只读）</button>
          </article>
        ))}
      </div>
    </div>
  )
}
