#!/usr/bin/env node
/*
 * 抓取 HBot 支持平台的官方文档到主 Skill 的 references/。
 *
 * 用法：
 *   node crawl-platform-docs.cjs feishu
 *   node crawl-platform-docs.cjs dingtalk
 *   node crawl-platform-docs.cjs wecom
 *   node crawl-platform-docs.cjs telegram
 *   node crawl-platform-docs.cjs onebot11
 *   node crawl-platform-docs.cjs discord --source <discord-api-docs 本地目录>
 *
 * 设计原则：
 * - 只抓官方站点/官方仓库，不抓第三方转载。
 * - 保留 source URL，页面正文不改写；索引单独生成。
 * - 失败页面写入 manifest，不静默丢。
 */
const fs = require('fs');
const path = require('path');

const mainSkill = 'C:/Users/MSUser/AppData/Local/Doubao/User Data/Default/.doubao/agent_mode/workspace/.user_skills/bot-platform-development';
const refsRoot = path.join(mainSkill, 'references');
const projectDocs = 'E:/GitHub/我的项目/hbot-master/docs/bot-platform-docs';

const UA = 'HBot-Docs-Crawler/1.0 (+local development)';
const CONCURRENCY = 6;

function ensure(dir) {
  fs.mkdirSync(dir, { recursive: true });
}

function slugFromUrl(url) {
  const u = new URL(url);
  let p = decodeURIComponent(u.pathname).replace(/^\/+|\/+$/g, '');
  p = p.replace(/\.md$/i, '').replace(/[?#].*$/, '');
  p = p.replace(/[\\/:*?"<>|]+/g, '__');
  return p.slice(0, 180) || 'index';
}

function titleOf(md, fallback) {
  const line = String(md).split(/\r?\n/).find(l => /^#\s+/.test(l));
  return line ? line.replace(/^#\s+/, '').trim() : fallback;
}

async function fetchText(url, retries = 3) {
  let last;
  for (let i = 0; i < retries; i++) {
    try {
      const res = await fetch(url, {
        headers: { 'user-agent': UA, accept: 'text/markdown,text/plain,text/html,*/*' },
        redirect: 'follow',
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return await res.text();
    } catch (e) {
      last = e;
      await new Promise(r => setTimeout(r, 400 * (i + 1)));
    }
  }
  throw last;
}

async function runPool(items, worker) {
  const results = new Array(items.length);
  let next = 0;
  async function lane() {
    while (true) {
      const i = next++;
      if (i >= items.length) return;
      results[i] = await worker(items[i], i);
    }
  }
  await Promise.all(Array.from({ length: Math.min(CONCURRENCY, items.length) }, lane));
  return results;
}

function writeManifest(outDir, manifest) {
  fs.writeFileSync(path.join(outDir, 'manifest.json'), JSON.stringify(manifest, null, 2), 'utf8');
}

function buildIndex(outDir, platformName, entries) {
  const ok = entries.filter(e => e.status === 'ok');
  const lines = [
    `# ${platformName} 官方文档快照`,
    '',
    `- 抓取时间：${new Date().toISOString()}`,
    `- 页面：${ok.length} / ${entries.length}`,
    '- 正文来自官方站点/官方仓库；本地只做格式转换和索引，不改写事实。',
    '- 先看本索引，再按需读单页；不要把整棵目录一次读进上下文。',
    '',
    '| 标题 | 本地文件 | 官方原文 |',
    '|---|---|---|',
    ...ok.map(e => `| ${e.title.replace(/\|/g, '\\|')} | \`${e.local}\` | ${e.source || e.url} |`),
  ];
  fs.writeFileSync(path.join(outDir, 'INDEX.md'), lines.join('\n') + '\n', 'utf8');
}

/* ---------------- Feishu ---------------- */

async function crawlFeishu() {
  const outDir = path.join(refsRoot, 'feishu-docs');
  ensure(path.join(outDir, 'pages'));
  const indexes = [
    ['消息', 'https://open.feishu.cn/llms-docs/zh-CN/llms-messaging.txt'],
    ['机器人', 'https://open.feishu.cn/llms-docs/zh-CN/llms-bot.txt'],
    ['事件与回调', 'https://open.feishu.cn/llms-docs/zh-CN/llms-events-and-callbacks.txt'],
    ['认证与授权', 'https://open.feishu.cn/llms-docs/zh-CN/llms-authenticate-and-authorize.txt'],
    ['群组', 'https://open.feishu.cn/llms-docs/zh-CN/llms-group-chat.txt'],
    ['API 调用指南', 'https://open.feishu.cn/llms-docs/zh-CN/llms-api-call-guide.txt'],
  ];
  const byUrl = new Map();
  for (const [section, indexUrl] of indexes) {
    try {
      const text = await fetchText(indexUrl);
      for (const m of text.matchAll(/https:\/\/open\.feishu\.cn\/document\/[^\s)\]"']+?\.md/g)) {
        byUrl.set(m[0], section);
      }
    } catch (e) {
      console.error(`[feishu] index failed ${indexUrl}: ${e.message}`);
    }
  }
  // 根索引里的机器人/消息入口也补上。
  try {
    const root = await fetchText('https://open.feishu.cn/llms.txt');
    for (const m of root.matchAll(/https:\/\/open\.feishu\.cn\/document\/[^\s)\]"']+?\.md/g)) {
      if (/bot|message|im-v1|event|callback/i.test(m[0]) && !byUrl.has(m[0])) byUrl.set(m[0], '根索引补充');
    }
  } catch {}

  const entries = [...byUrl.entries()].map(([url, section]) => ({ url, section }));
  const manifest = await runPool(entries, async (e) => {
    const local = `pages/${slugFromUrl(e.url)}.md`;
    try {
      const md = await fetchText(e.url);
      const title = titleOf(md, slugFromUrl(e.url));
      const body = `---\nsource: ${e.url}\ntitle: ${JSON.stringify(title)}\nsection: ${JSON.stringify(e.section)}\n---\n\n${md.trim()}\n`;
      fs.writeFileSync(path.join(outDir, local), body, 'utf8');
      return { ...e, title, local, status: 'ok' };
    } catch (err) {
      return { ...e, title: slugFromUrl(e.url), local: null, status: 'error', error: String(err.message || err) };
    }
  });
  writeManifest(outDir, manifest);
  buildIndex(outDir, '飞书 / Lark', manifest);
  return summarize('feishu', outDir, manifest);
}

/* ---------------- DingTalk ---------------- */

function parseDingTalkEntries(text) {
  const out = [];
  for (const line of text.split(/\r?\n/)) {
    const m = line.match(/^- \[([^\]]+)\]\((https:\/\/open\.dingtalk\.com\/[^)]+?\.md)\)/);
    if (m) out.push({ title: m[1], url: m[2] });
  }
  return out;
}

function dingtalkRelevant(title) {
  return /机器人|群|单聊|会话|消息|卡片|互动|Stream|stream|事件订阅|事件推送|回调|webhook|Webhook/.test(title)
    && !/直播|视频会议|日程|日历|考勤|审批|报销|钉盘|通讯录|部门|员工|离职|入职|合同|发票|邮箱|会议|短信|电话|智能人事|招聘|绩效|OKR|日志|报表|数据资产|存储|云盘|知识库|AI助理|大模型|语音|设备|门禁|硬件|MFA|SSO|版权|水印|审计|组织|角色|标签|工作台|酷应用|小程序|连接器|连接平台/.test(title);
}

async function crawlDingtalk() {
  const outDir = path.join(refsRoot, 'dingtalk-docs');
  ensure(path.join(outDir, 'pages'));
  const indexes = [
    ['服务端 API', 'https://open.dingtalk.com/llms-docs/zh-CN/llms-open-app-server-api.txt'],
    ['事件订阅', 'https://open.dingtalk.com/llms-docs/zh-CN/llms-open-app-events.txt'],
    ['API 目录', 'https://open.dingtalk.com/llms-docs/zh-CN/llms-catalog-api.txt'],
    ['事件目录', 'https://open.dingtalk.com/llms-docs/zh-CN/llms-catalog-events.txt'],
  ];
  const byUrl = new Map();
  for (const [section, indexUrl] of indexes) {
    try {
      const text = await fetchText(indexUrl);
      for (const e of parseDingTalkEntries(text)) {
        if (dingtalkRelevant(e.title) && !byUrl.has(e.url)) byUrl.set(e.url, { ...e, section });
      }
    } catch (e) {
      console.error(`[dingtalk] index failed ${indexUrl}: ${e.message}`);
    }
  }
  const entries = [...byUrl.values()];
  const manifest = await runPool(entries, async (e) => {
    const local = `pages/${slugFromUrl(e.url)}.md`;
    try {
      const md = await fetchText(e.url);
      const title = titleOf(md, e.title);
      const body = `---\nsource: ${e.url}\ntitle: ${JSON.stringify(title)}\nsection: ${JSON.stringify(e.section)}\n---\n\n${md.trim()}\n`;
      fs.writeFileSync(path.join(outDir, local), body, 'utf8');
      return { ...e, title, local, status: 'ok' };
    } catch (err) {
      return { ...e, title: e.title, local: null, status: 'error', error: String(err.message || err) };
    }
  });
  writeManifest(outDir, manifest);
  buildIndex(outDir, '钉钉开放平台', manifest);
  return summarize('dingtalk', outDir, manifest);
}

/* ---------------- Telegram ---------------- */

async function crawlTelegram() {
  const outDir = path.join(refsRoot, 'telegram-docs');
  ensure(outDir);
  const pages = [
    ['Bot API 总览', 'https://core.telegram.org/bots/api.md', 'bot-api.md'],
    ['Bot API 类型', 'https://core.telegram.org/bots/api/types.md', 'bot-api-types.md'],
    ['Bot 介绍', 'https://core.telegram.org/bots.md', 'bots.md'],
    ['Bot FAQ', 'https://core.telegram.org/bots/faq.md', 'bot-faq.md'],
  ];
  const manifest = await runPool(pages, async ([title, url, local]) => {
    try {
      const md = await fetchText(url);
      const body = `---\nsource: ${url}\ntitle: ${JSON.stringify(title)}\n---\n\n${md.trim()}\n`;
      fs.writeFileSync(path.join(outDir, local), body, 'utf8');
      return { title, url, local, status: 'ok' };
    } catch (err) {
      return { title, url, local: null, status: 'error', error: String(err.message || err) };
    }
  });
  writeManifest(outDir, manifest);
  buildIndex(outDir, 'Telegram Bot API', manifest);
  return summarize('telegram', outDir, manifest);
}

/* ---------------- OneBot 11 ---------------- */

async function crawlOneBot11() {
  const outDir = path.join(refsRoot, 'onebot11-docs');
  ensure(outDir);
  const base = 'https://raw.githubusercontent.com/botuniverse/onebot-11/master/';
  const files = [
    ['介绍', 'README.md'],
    ['通信概述', 'communication/README.md'],
    ['HTTP', 'communication/http.md'],
    ['HTTP POST', 'communication/http-post.md'],
    ['正向 WebSocket', 'communication/ws.md'],
    ['反向 WebSocket', 'communication/ws-reverse.md'],
    ['鉴权', 'communication/authorization.md'],
    ['消息概述', 'message/README.md'],
    ['字符串格式', 'message/string.md'],
    ['数组格式', 'message/array.md'],
    ['消息段类型', 'message/segment.md'],
    ['API 概述', 'api/README.md'],
    ['公开 API', 'api/public.md'],
    ['隐藏 API', 'api/hidden.md'],
    ['事件概述', 'event/README.md'],
    ['消息事件', 'event/message.md'],
    ['通知事件', 'event/notice.md'],
    ['请求事件', 'event/request.md'],
    ['元事件', 'event/meta.md'],
  ];
  const manifest = await runPool(files, async ([title, rel]) => {
    const url = base + rel;
    const local = rel.replace(/\//g, '__');
    try {
      const md = await fetchText(url);
      const body = `---\nsource: ${url}\ntitle: ${JSON.stringify(title)}\n---\n\n${md.trim()}\n`;
      fs.writeFileSync(path.join(outDir, local), body, 'utf8');
      return { title, url, local, status: 'ok' };
    } catch (err) {
      return { title, url, local: null, status: 'error', error: String(err.message || err) };
    }
  });
  writeManifest(outDir, manifest);
  buildIndex(outDir, 'OneBot 11', manifest);
  return summarize('onebot11', outDir, manifest);
}

/* ---------------- Discord ---------------- */

function walkFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkFiles(p));
    else out.push(p);
  }
  return out;
}

async function crawlDiscord(sourceDir) {
  if (!sourceDir || !fs.existsSync(sourceDir)) throw new Error('缺少 --source <discord-api-docs 本地目录>');
  const outDir = path.join(refsRoot, 'discord-docs');
  ensure(path.join(outDir, 'pages'));
  const files = walkFiles(sourceDir).filter(f => f.endsWith('.mdx') || f.endsWith('.md'));
  const manifest = [];
  for (const file of files) {
    const rel = path.relative(sourceDir, file).replace(/\\/g, '/');
    const local = `pages/${rel.replace(/\.(mdx|md)$/i, '.md')}`;
    const md = fs.readFileSync(file, 'utf8');
    const title = titleOf(md, rel);
    ensure(path.dirname(path.join(outDir, local)));
    fs.writeFileSync(path.join(outDir, local), `---\nsource: https://docs.discord.com/${rel.replace(/\.(mdx|md)$/i, '')}\ntitle: ${JSON.stringify(title)}\n---\n\n${md.trim()}\n`, 'utf8');
    manifest.push({ title, url: `https://docs.discord.com/${rel.replace(/\.(mdx|md)$/i, '')}`, local, status: 'ok' });
  }
  // 保留 Mintlify 导航配置，便于溯源目录。
  const docsJson = path.join(sourceDir, '..', 'docs.json');
  if (fs.existsSync(docsJson)) fs.copyFileSync(docsJson, path.join(outDir, 'docs.json'));
  writeManifest(outDir, manifest);
  buildIndex(outDir, 'Discord Developer Platform', manifest);
  return summarize('discord', outDir, manifest);
}

/* ---------------- WeCom ---------------- */

async function crawlWecom() {
  const outDir = path.join(refsRoot, 'wecom-docs');
  ensure(path.join(outDir, 'pages'));
  const navUrl = 'https://developer.work.weixin.qq.com/document/path/91770';
  const html = await fetchText(navUrl);
  const byUrl = new Map();
  const re = /<a href="(\/document\/path\/\d+)"[^>]*class="ep-doc-item"[^>]*>([\s\S]*?)<\/a>/g;
  for (const m of html.matchAll(re)) {
    const title = m[2].replace(/<[^>]+>/g, '').replace(/\s+/g, ' ').trim();
    if (title) byUrl.set(`https://developer.work.weixin.qq.com${m[1]}`, title);
  }
  const relevant = [...byUrl.entries()].filter(([, title]) =>
    /机器人|消息|群|会话|回调|事件|接收|发送|加密|解密|验证|token|素材|媒体|客服|应用|概述|开发指南|服务端 API|主动|被动|模板卡片|图文|文件|图片|语音|视频|文本|markdown/i.test(title)
  );
  const manifest = await runPool(relevant, async ([url, navTitle]) => {
    const local = `pages/${slugFromUrl(url)}.md`;
    try {
      const page = await fetchText(url);
      const article = extractWecomArticle(page);
      const title = navTitle || slugFromUrl(url);
      const body = `---\nsource: ${url}\ntitle: ${JSON.stringify(title)}\n---\n\n# ${title}\n\n${article}\n`;
      fs.writeFileSync(path.join(outDir, local), body, 'utf8');
      return { title, url, local, status: 'ok' };
    } catch (err) {
      return { title: navTitle, url, local: null, status: 'error', error: String(err.message || err) };
    }
  });
  writeManifest(outDir, manifest);
  buildIndex(outDir, '企业微信开发者中心', manifest);
  return summarize('wecom', outDir, manifest);
}

function extractWecomArticle(html) {
  // 页面是服务端渲染：先取正文区域，再剥掉导航/脚本。
  let s = html;
  const start = s.search(/<div[^>]+id="js-ep-doc-article"|<div[^>]+class="[^"]*ep-doc-article/);
  if (start >= 0) s = s.slice(start);
  const end = s.search(/<div[^>]+class="[^"]*ep-doc-footer|<footer|id="js-ep-doc-comment/);
  if (end > 500) s = s.slice(0, end);
  s = s
    .replace(/<script[\s\S]*?<\/script>/gi, '')
    .replace(/<style[\s\S]*?<\/style>/gi, '')
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<\/(p|div|li|h[1-6]|tr|pre|blockquote)>/gi, '\n')
    .replace(/<li[^>]*>/gi, '- ')
    .replace(/<h1[^>]*>/gi, '# ')
    .replace(/<h2[^>]*>/gi, '## ')
    .replace(/<h3[^>]*>/gi, '### ')
    .replace(/<h4[^>]*>/gi, '#### ')
    .replace(/<[^>]+>/g, '')
    .replace(/&nbsp;/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  return s.slice(0, 200000);
}

function summarize(name, outDir, manifest) {
  const ok = manifest.filter(x => x.status === 'ok').length;
  const err = manifest.length - ok;
  let bytes = 0;
  for (const f of walkFiles(outDir)) bytes += fs.statSync(f).size;
  const result = { platform: name, outDir, total: manifest.length, ok, error: err, bytes };
  console.log(JSON.stringify(result, null, 2));
  return result;
}

const platform = process.argv[2];
const sourceIdx = process.argv.indexOf('--source');
const source = sourceIdx >= 0 ? process.argv[sourceIdx + 1] : null;

(async () => {
  if (platform === 'feishu') await crawlFeishu();
  else if (platform === 'dingtalk') await crawlDingtalk();
  else if (platform === 'telegram') await crawlTelegram();
  else if (platform === 'onebot11') await crawlOneBot11();
  else if (platform === 'discord') await crawlDiscord(source);
  else if (platform === 'wecom') await crawlWecom();
  else {
    console.error('usage: node crawl-platform-docs.cjs <feishu|dingtalk|wecom|telegram|onebot11|discord> [--source DIR]');
    process.exit(2);
  }
})().catch(err => { console.error(err); process.exit(1); });
