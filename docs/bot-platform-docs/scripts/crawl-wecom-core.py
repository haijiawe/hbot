# -*- coding: utf-8 -*-
"""抓取企业微信「服务端 API」里与 HBot Bot 接入直接相关的官方页。

依赖：requests、beautifulsoup4、markdownify。
  python -m pip install requests beautifulsoup4 markdownify

不追求整站镜像：企业微信文档的客户端 API/会议/邮件/微盘等页面与 HBot 适配器无关。
这里保留：
- 官方服务端 API 全量导航索引（便于按需再抓）；
- 认证、回调、应用消息、消息/事件格式、群聊、素材、智能机器人、客服消息等核心页全文。
"""
import json
import os
import re
import sys
import time
from datetime import datetime, timezone

import requests
from bs4 import BeautifulSoup
from markdownify import markdownify as md

ROOT = r'C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\references\wecom-docs'
BASE = 'https://developer.work.weixin.qq.com'
NAV_URL = BASE + '/document/path/90664'
HEADERS = {'user-agent': 'HBot-Docs-Crawler/1.0 (+local development)'}

CORE = [
    ('90664', '开发前必读'),
    ('90665', '基本概念介绍'),
    ('91039', '获取 access_token'),
    ('90930', '回调配置'),
    ('92520', '获取企业微信接口 IP 段'),
    ('92521', '获取企业微信回调 IP 段'),
    ('101521', '自建应用与智能机器人的对接'),
    ('95884', '自建应用与第三方应用的对接'),
    ('90236', '发送应用消息'),
    ('94888', '更新模版卡片消息'),
    ('94867', '撤回应用消息'),
    ('90239', '消息格式'),
    ('90240', '事件格式'),
    ('90241', '被动回复消息格式'),
    ('90244', '群聊会话概述'),
    ('90245', '创建群聊会话'),
    ('98913', '修改群聊会话'),
    ('98914', '获取群聊会话'),
    ('90248', '应用推送消息'),
    ('99110', '消息推送配置说明'),
    ('91770', '群机器人消息推送配置说明'),
    ('100719', '智能机器人接收消息'),
    ('101027', '智能机器人接收事件'),
    ('101031', '智能机器人被动回复消息'),
    ('101032', '智能机器人模板卡片类型'),
    ('101033', '回调和回复的加解密方案'),
    ('101138', '智能机器人主动回复消息'),
    ('101463', '智能机器人长连接'),
    ('101468', 'API 模式机器人文档使用说明'),
    ('100989', '获取群聊列表'),
    ('101028', '获取群聊会话'),
    ('101029', '修改群聊会话'),
    ('90253', '上传临时素材'),
    ('90256', '上传图片'),
    ('90254', '获取临时素材'),
    ('90255', '获取高清语音素材'),
    ('90307', '加解密库下载与返回码'),
    ('90968', '加解密方案说明'),
    ('101039', '智能机器人概述'),
    ('94670', '客服接收消息和事件'),
    ('94677', '客服发送消息'),
    ('95122', '发送欢迎语等事件响应消息'),
]


def fetch(url, tries=4):
    last = None
    for i in range(tries):
        try:
            r = requests.get(url, headers=HEADERS, timeout=60)
            r.raise_for_status()
            return r.text
        except Exception as e:  # noqa: BLE001
            last = e
            time.sleep(2 * (i + 1))
    raise last


def title_from_soup(soup, fallback):
    for sel in ['#js-ep-doc-cnt-title', 'h1', 'title']:
        el = soup.select_one(sel)
        if el:
            text = el.get_text(' ', strip=True)
            if text:
                text = re.sub(r'\s*最后更新[:：].*$', '', text)
                return re.sub(r'\s*-\s*文档.*$', '', text).strip()
    return fallback


def main():
    os.makedirs(os.path.join(ROOT, 'pages'), exist_ok=True)

    nav_html = fetch(NAV_URL)
    nav_soup = BeautifulSoup(nav_html, 'html.parser')
    official = {}
    for a in nav_soup.select('a.ep-doc-item'):
        href = a.get('href') or ''
        title = a.get_text(' ', strip=True)
        if href.startswith('/document/path/') and title:
            official[href.split('/')[-1]] = title

    # 官方服务端 API 全量导航：只存索引，不把 900+ 页正文塞进上下文。
    index_lines = [
        '# 企业微信服务端 API 官方导航索引',
        '',
        f'- 来源：{NAV_URL}',
        f'- 抓取时间：{datetime.now(timezone.utc).isoformat()}',
        f'- 页面：{len(official)}',
        '- 本文件只列官方导航；核心页全文见 `INDEX.md`。',
        '',
        '| 标题 | 官方原文 |',
        '|---|---|',
    ]
    for doc_id, title in official.items():
        index_lines.append(f'| {title.replace("|", "\\|")} | {BASE}/document/path/{doc_id} |')
    with open(os.path.join(ROOT, 'OFFICIAL-INDEX.md'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(index_lines) + '\n')

    manifest = []
    for doc_id, fallback_title in CORE:
        url = f'{BASE}/document/path/{doc_id}'
        local = f'pages/document__path__{doc_id}.md'
        try:
            html = fetch(url)
            soup = BeautifulSoup(html, 'html.parser')
            title = title_from_soup(soup, official.get(doc_id, fallback_title))
            body_el = soup.select_one('#js-ep-doc-cnt-md')
            if body_el is None:
                raise RuntimeError('找不到正文 #js-ep-doc-cnt-md')
            text = md(str(body_el), heading_style='ATX', strip=['img', 'script', 'style']).strip()
            text = re.sub(r'\n{3,}', '\n\n', text)
            content = (
                f'---\nsource: {url}\ntitle: {json.dumps(title, ensure_ascii=False)}\n---\n\n'
                f'{text}\n'
            )
            with open(os.path.join(ROOT, local), 'w', encoding='utf-8') as f:
                f.write(content)
            manifest.append({'title': title, 'url': url, 'local': local, 'status': 'ok'})
            print('OK', doc_id, title, len(text))
        except Exception as e:  # noqa: BLE001
            manifest.append({'title': fallback_title, 'url': url, 'local': None, 'status': 'error', 'error': str(e)})
            print('ERR', doc_id, e, file=sys.stderr)
        time.sleep(0.4)

    with open(os.path.join(ROOT, 'manifest.json'), 'w', encoding='utf-8') as f:
        json.dump(manifest, f, ensure_ascii=False, indent=2)

    ok = [x for x in manifest if x['status'] == 'ok']
    lines = [
        '# 企业微信官方文档快照',
        '',
        f'- 抓取时间：{datetime.now(timezone.utc).isoformat()}',
        f'- 核心页：{len(ok)} / {len(manifest)}',
        f'- 官方服务端 API 导航：{len(official)} 页，见 `OFFICIAL-INDEX.md`',
        '- 正文来自企业微信开发者中心；本地只做 HTML→Markdown 和索引，不改写事实。',
        '- 先看本索引，再按需读单页；不要把整棵目录一次读进上下文。',
        '',
        '| 标题 | 本地文件 | 官方原文 |',
        '|---|---|---|',
    ]
    for e in ok:
        lines.append(f'| {e["title"].replace("|", "\\|")} | `{e["local"]}` | {e["url"]} |')
    with open(os.path.join(ROOT, 'INDEX.md'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')

    total_bytes = 0
    for dirpath, _, filenames in os.walk(ROOT):
        for name in filenames:
            total_bytes += os.path.getsize(os.path.join(dirpath, name))
    print(json.dumps({'total': len(manifest), 'ok': len(ok), 'official_index': len(official), 'bytes': total_bytes}, ensure_ascii=False, indent=2))


if __name__ == '__main__':
    main()
