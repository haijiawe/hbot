import { defineBot } from 'hbot';
import { handleBasic } from './basic';
import ahsai from './features/ahsai';
import aiimage from './features/aiimage';
import airecord from './features/airecord';
import alipayvoice from './features/alipayvoice';
import animetrace from './features/animetrace';
import b14 from './features/b14';
import baiduaudit from './features/baiduaudit';
import base64gua from './features/base64gua';
import baseamasiro from './features/baseamasiro';
import bilibili from './features/bilibili';
import biliCover from './features/bilicover';
import bilibiliParse from './features/bilibiliparse';
import bilibilipush from './features/bilibilipush';
import bookReview from './features/book_review';
import breakrepeat from './features/breakrepeat';
import checkin from './features/checkin';
import chatcount from './features/chatcount';
import chouxianghua from './features/chouxianghua';
import chrev from './features/chrev';
import cpstory from './features/cpstory';
import crypter from './features/crypter';
import danbooru from './features/danbooru';
import dice from './features/dice';
import dish from './features/dish';
import draw from './features/draw';
import drawlots from './features/drawlots';
import driftBottle from './features/drift_bottle';
import emozi from './features/emozi';
import emojimix from './features/emojimix';
import event from './features/event';
import font from './features/font';
import fortune from './features/fortune';
import gif from './features/gif';
import github from './features/github';
import guard from './features/guard';
import guess from './features/guess';
import guessmusic from './features/guessmusic';
import handou from './features/handou';
import hitokoto from './features/hitokoto';
import hs from './features/hs';
import hyaku from './features/hyaku';
import jandan from './features/jandan';
import joke from './features/joke';
import jptingroom from './features/jptingroom';
import keyword from './features/keyword';
import kfcCrazyThursday from './features/kfccrazythursday';
import kokomi from './features/kokomi';
import mcfish from './features/mcfish';
import midicreate from './features/midicreate';
import minecraftObserver from './features/minecraftobserver';
import movies from './features/movies';
import music from './features/music';
import nbnhhsh from './features/nbnhhsh';
import nihongo from './features/nihongo';
import novel from './features/novel';
import omikuji from './features/omikuji';
import pick from './features/pick';
import pig from './features/pig';
import poker from './features/poker';
import poll from './features/poll';
import qzone from './features/qzone';
import quote from './features/quote';
import rank from './features/rank';
import realcugan from './features/realcugan';
import reborn from './features/reborn';
import rss from './features/rss';
import rules from './features/rules';
import saucenao from './features/saucenao';
import shindan from './features/shindan';
import sleepManage from './features/sleep_manage';
import steam from './features/steam';
import system from './features/system';
import tarot from './features/tarot';
import thesaurus from './features/thesaurus';
import tiangou from './features/tiangou';
import tracemoe from './features/tracemoe';
import translate from './features/translate';
import vtbQuotation from './features/vtb_quotation';
import wallet from './features/wallet';
import wantquotes from './features/wantquotes';
import warframeapi from './features/warframeapi';
import weather from './features/weather';
import wordCount from './features/word_count';
import wordle from './features/wordle';
import wtf from './features/wtf';
import ygocdb from './features/ygocdb';
import ygotrade from './features/ygotrade';
import ymgal from './features/ymgal';

// 功能包不是宿主运行时插件：这个入口显式 import 它们，宿主只负责扫描清单、
// 按 `commands` 路由 `ctx.command`、按 `rateLimit` 限流、把本会话开关放进
// `ctx.feature`。新增一个玩法 = 新建 `src/features/<id>/` + 在这里 import。
const ROUTED = [
  system,
  rules,
  checkin,
  chatcount,
  chouxianghua,
  chrev,
  cpstory,
  crypter,
  b14,
  base64gua,
  baseamasiro,
  bilibili,
  biliCover,
  bilibiliParse,
  bookReview,
  keyword,
  kfcCrazyThursday,
  kokomi,
  mcfish,
  nihongo,
  dice,
  dish,
  draw,
  drawlots,
  driftBottle,
  emozi,
  rank,
  reborn,
  poll,
  quote,
  pick,
  translate,
  guess,
  handou,
  hitokoto,
  hyaku,
  fortune,
  omikuji,
  joke,
  github,
  weather,
  music,
  minecraftObserver,
  movies,
  nbnhhsh,
  rss,
  tarot,
  tiangou,
  tracemoe,
  poker,
  wordCount,
  wordle,
  sleepManage,
  steam,
  wallet,
  vtbQuotation,
  warframeapi,
  ygocdb,
  ygotrade,
  ymgal,
  // 平台 API / 凭据类玩法：默认关闭，开启前先配 permissions 与功能配置。
  ahsai,
  aiimage,
  airecord,
  alipayvoice,
  animetrace,
  baiduaudit,
  bilibilipush,
  danbooru,
  event,
  font,
  gif,
  guessmusic,
  hs,
  jandan,
  jptingroom,
  midicreate,
  novel,
  pig,
  qzone,
  realcugan,
  saucenao,
  shindan,
  wantquotes,
  wtf,
];
// 无命令也要看普通消息的功能包；`keyword` / `thesaurus` 默认只在被启用时回，
// `breakrepeat` 用来打断连续复读。命令消息由上面的 `ROUTED` 分支处理。
const ALWAYS = [keyword, guard, breakrepeat, thesaurus, emojimix, tracemoe];

export default defineBot({
  async onMessage(ctx) {
    const raw = (ctx.text ?? '').trim();
    // 纯图片消息的 text 是空串，但附件仍然值得交给搜番这类包。
    if (raw.length === 0 && (ctx.attachments?.length ?? 0) === 0) return;
    if (await handleBasic(ctx)) return;

    // 命令已经被宿主路由到唯一一个功能包；这里只负责调用它。
    // 被关掉的功能包不会拿到 `ctx.command`，所以不需要再判开关。
    if (ctx.command) {
      const feature = ROUTED.find((item) => item.id === ctx.command?.featureId);
      if (feature) await feature.onMessage(ctx);
      return;
    }

    // 没有命中命令的消息：只交给无命令功能包（关键词、默认沉默、风控提醒）。
    for (const feature of ALWAYS) {
      if (!ctx.feature.enabled(feature.id)) continue;
      await feature.onMessage(ctx);
    }
  },
});
