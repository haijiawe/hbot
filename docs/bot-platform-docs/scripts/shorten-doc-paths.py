# -*- coding: utf-8 -*-
"""把官方文档里过长的本地文件名缩短，避免 Windows MAX_PATH 读不到。

只改本地文件名和 manifest/index，不改正文、标题、官方 URL。
"""
import hashlib
import json
import os
import re
import sys

ROOT = r'C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\references'
LIMIT = int(sys.argv[2]) if len(sys.argv) > 2 else 240
PLATFORM = sys.argv[1] if len(sys.argv) > 1 else 'feishu-docs'
HEADERS = {
    'feishu-docs': '飞书 / Lark 官方文档快照',
    'dingtalk-docs': '钉钉开放平台 官方文档快照',
    'telegram-docs': 'Telegram 官方文档快照',
    'discord-docs': 'Discord 官方文档快照',
    'wecom-docs': '企业微信官方文档快照',
    'onebot11-docs': 'OneBot 11 官方规范快照',
}


def long_path(p):
    p = os.path.abspath(p)
    return p if p.startswith('\\\\?\\') else '\\\\?\\' + p


def read_json(p):
    with open(long_path(p), encoding='utf-8') as f:
        return json.load(f)


def write_text(p, text):
    with open(long_path(p), 'w', encoding='utf-8') as f:
        f.write(text)


def slug_from_url(url):
    tail = url.rstrip('/').split('/')[-1]
    tail = re.sub(r'\.md$', '', tail)
    tail = re.sub(r'[^A-Za-z0-9._-]+', '-', tail).strip('-')
    return tail[:48] or 'page'


def main():
    root = os.path.join(ROOT, PLATFORM)
    manifest = read_json(os.path.join(root, 'manifest.json'))
    renamed = []
    for i, e in enumerate(manifest):
        if e.get('status') != 'ok' or not e.get('local'):
            continue
        full = os.path.join(root, e['local'])
        if len(os.path.abspath(full)) <= LIMIT:
            continue
        digest = hashlib.sha1((e.get('url') or e.get('source') or e['local']).encode('utf-8')).hexdigest()[:8]
        new_name = f'p{i:03d}-{slug_from_url(e.get("url") or "")}-{digest}.md'
        new_rel = os.path.join('pages', new_name)
        new_full = os.path.join(root, new_rel)
        os.makedirs(os.path.dirname(long_path(new_full)), exist_ok=True)
        os.replace(long_path(full), long_path(new_full))
        renamed.append((e['local'], new_rel, len(os.path.abspath(full))))
        e['local'] = new_rel

    write_text(os.path.join(root, 'manifest.json'), json.dumps(manifest, ensure_ascii=False, indent=2))

    ok = [x for x in manifest if x.get('status') == 'ok']
    lines = [
        f'# {HEADERS.get(PLATFORM, PLATFORM)}',
        '',
        f'- 页面：{len(ok)} / {len(manifest)}',
        '- 正文来自官方站点/官方仓库；本地只做格式转换和索引，不改写事实。',
        '- 先看本索引，再按需读单页；不要把整棵目录一次读进上下文。',
        '',
        '| 标题 | 本地文件 | 官方原文 |',
        '|---|---|---|',
    ]
    for e in ok:
        lines.append(f'| {str(e.get("title", "")).replace("|", "\\|")} | `{e["local"]}` | {e.get("url") or e.get("source") or ""} |')
    write_text(os.path.join(root, 'INDEX.md'), '\n'.join(lines) + '\n')

    print(json.dumps({'platform': PLATFORM, 'renamed': len(renamed), 'items': renamed}, ensure_ascii=False, indent=2))


if __name__ == '__main__':
    main()
