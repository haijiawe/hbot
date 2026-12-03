// GitHub 仓库搜索：只走公开 GitHub Search API，不需要 token。
//
// 默认关闭。打开前把 `api.github.com` 加进 `permissions.http`；
// 未认证请求有速率限制，搜索失败时只提示检查权限/额度，不伪造结果。
import { reply, type FeatureModule } from 'hbot';

const MAX_QUERY_CHARS = 80;
const MAX_RESULTS = 3;

interface Repository {
  full_name?: unknown;
  html_url?: unknown;
  description?: unknown;
  stargazers_count?: unknown;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

export const githubFeature: FeatureModule = {
  id: 'github',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      reply('用法：/github rust；只搜索公开仓库，返回前 3 个结果。');
      return;
    }
    if (query.length > MAX_QUERY_CHARS) {
      reply('关键词太长，最多 ' + String(MAX_QUERY_CHARS) + ' 个字符。');
      return;
    }

    const url =
      'https://api.github.com/search/repositories?q=' +
      encodeURIComponent(query) +
      '&sort=stars&order=desc&per_page=' +
      String(MAX_RESULTS);
    try {
      const response = await ctx.http.get(url, {
        timeoutMs: 8000,
        headers: {
          Accept: 'application/vnd.github+json',
          'User-Agent': 'hbot-community',
        },
      });
      if (response.status !== 200) {
        reply('GitHub 返回 HTTP ' + response.status + '，检查权限或稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as { items?: Repository[] };
      const items = Array.isArray(data.items) ? data.items : [];
      if (items.length === 0) {
        reply('没有找到与「' + query + '」匹配的公开仓库。');
        return;
      }
      const lines = items.slice(0, MAX_RESULTS).map((item, index) => {
        const name = textOf(item.full_name, 120) || '(未命名仓库)';
        const url = textOf(item.html_url, 240);
        const description = textOf(item.description, 120);
        const stars = Number(item.stargazers_count);
        return (
          index +
          1 +
          '. ' +
          name +
          '（★ ' +
          (Number.isFinite(stars) ? stars : 0) +
          '）' +
          (description === '' ? '' : '\n   ' + description) +
          (url === '' ? '' : '\n   ' + url)
        );
      });
      reply('GitHub 搜索「' + query + '」：\n' + lines.join('\n'));
    } catch (error) {
      ctx.log('GitHub 搜索失败：' + String(error));
      reply(
        'GitHub 搜索失败：检查 hbot.json 的 permissions.http 是否允许 api.github.com，' +
          '以及本会话是否已打开 GitHub 搜索。',
      );
    }
  },
};

export default githubFeature;
