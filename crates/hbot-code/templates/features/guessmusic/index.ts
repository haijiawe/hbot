// 猜歌：iTunes Search API 的 30 秒 preview，答案按会话写进 `ctx.kv`。
//
// 不带参数 = 出新题；`/猜歌 答案` = 读上一题答案。音频由宿主下载并校验 audio/*。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const SEARCH = 'https://itunes.apple.com/search';
const KEY_PREFIX = 'guessmusic:last:';
const TOPICS = ['Jay Chou', 'Taylor Swift', 'Joe Hisaishi', 'Teresa Teng', 'Mayday', 'Adele'];

type Track = {
  trackName?: string;
  artistName?: string;
  previewUrl?: string;
};

type SearchResponse = { resultCount?: number; results?: Track[] };

type Answer = { track: string; artist: string };

async function fetchTracks(ctx: MessageCtx, term: string): Promise<Track[]> {
  const url =
    SEARCH +
    '?term=' + encodeURIComponent(term) +
    '&entity=song&limit=10&country=us';
  const response = await ctx.http.get(url, {
    timeoutMs: 10000,
    headers: { Accept: 'application/json' },
  });
  if (response.status !== 200) throw new Error('HTTP_' + response.status);
  const payload = JSON.parse(response.body) as SearchResponse;
  return (payload.results ?? []).filter(
    (item) =>
      typeof item.previewUrl === 'string' &&
      /^https:\/\//i.test(item.previewUrl) &&
      typeof item.trackName === 'string' &&
      typeof item.artistName === 'string',
  );
}

export const guessMusicFeature: FeatureModule = {
  id: 'guessmusic',
  async onMessage(ctx: MessageCtx) {
    const argument = (ctx.command?.args ?? '').trim();

    if (argument === '答案' || argument === 'answer') {
      const answer = (await ctx.kv.get(KEY_PREFIX + ctx.conversationId)) as Answer | null;
      if (answer === null || typeof answer !== 'object') {
        reply('还没有出过题，先发 /猜歌。');
      } else {
        reply('上一题答案：' + answer.artist + ' - ' + answer.track);
      }
      return;
    }

    const term =
      argument !== ''
        ? argument.slice(0, 40)
        : (TOPICS[Math.floor(Math.random() * TOPICS.length)] as string);

    let tracks: Track[];
    try {
      tracks = await fetchTracks(ctx, term);
    } catch (error) {
      ctx.log('guessmusic 搜索失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('猜歌需要 permissions.http 允许 itunes.apple.com。');
      } else {
        reply('iTunes 搜索暂时不可用，请稍后再试。');
      }
      return;
    }
    if (tracks.length === 0) {
      reply('没有找到「' + term + '」的可试听歌曲，换个关键词试试。');
      return;
    }

    const track = tracks[Math.floor(Math.random() * tracks.length)] as Track;
    const answer: Answer = {
      track: track.trackName ?? '未知歌曲',
      artist: track.artistName ?? '未知歌手',
    };
    try {
      await ctx.kv.set(KEY_PREFIX + ctx.conversationId, answer);
    } catch (error) {
      ctx.log('guessmusic 写答案失败：' + String(error));
    }

    reply('听这段 30 秒前奏，猜歌名和歌手；发送 /猜歌 答案 看答案。');
    try {
      await ctx.sendAudio(ctx.conversationId, track.previewUrl as string);
    } catch (error) {
      ctx.log('guessmusic 音频发送失败：' + String(error));
      reply('试听音频发送失败：检查 capabilities.send 与 permissions.http 是否允许 audio-ssl.itunes.apple.com。');
    }
  },
};

export default guessMusicFeature;
