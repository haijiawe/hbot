// 学习助手：出题、答题、错题本、学习计划与进度。
//
// 题库 = 5 道内置题 + 会话自定义题；自定义题最多 100 道，只有
// `study.managers` 里的平台 ID 能添加。答题记录只存本地 KV，不对接学校系统。
import { reply, type FeatureModule } from 'hbot';

const MAX_CUSTOM = 100;
const MAX_TEXT = 300;
const PENDING_TTL_MS = 10 * 60 * 1000;
const WRONG_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const PLAN_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const SCORE_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_WRONG = 50;

interface Question {
  id: string;
  question: string;
  options: string[];
  answer: number;
  explain: string;
}

interface Pending {
  qid: string;
  at: number;
}

interface Score {
  correct: number;
  total: number;
}

interface Plan {
  goal: string;
  minutes: number;
  at: number;
}

interface WrongRow {
  question: string;
  answer: string;
  at: number;
}

const DEFAULT_QUESTIONS: Question[] = [
  {
    id: 'D1',
    question: 'HTTP 200 状态码表示什么？',
    options: ['请求成功', '未找到', '服务器错误', '重定向'],
    answer: 0,
    explain: '2xx 表示成功，200 是最常见的成功响应。',
  },
  {
    id: 'D2',
    question: 'JavaScript 的 === 与 == 的主要区别是？',
    options: ['=== 只比较值', '=== 比较值和类型', '=== 只比较类型', '两者完全一样'],
    answer: 1,
    explain: '=== 是严格相等，不做隐式类型转换。',
  },
  {
    id: 'D3',
    question: 'SQL 中筛选分组结果应使用哪个关键字？',
    options: ['WHERE', 'HAVING', 'ORDER BY', 'LIMIT'],
    answer: 1,
    explain: 'WHERE 过滤行，HAVING 过滤 GROUP BY 之后的分组。',
  },
  {
    id: 'D4',
    question: '查看 Git 工作区状态用哪个命令？',
    options: ['git status', 'git log', 'git remote', 'git tag'],
    answer: 0,
    explain: 'git status 显示已修改、已暂存和未跟踪文件。',
  },
  {
    id: 'D5',
    question: '一个字节等于多少位？',
    options: ['4 位', '8 位', '16 位', '32 位'],
    answer: 1,
    explain: '1 byte = 8 bits。',
  },
];

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function questionsOf(value: unknown): Question[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Question => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Question>;
    return (
      typeof item.id === 'string' &&
      typeof item.question === 'string' &&
      item.question.trim().length > 0 &&
      Array.isArray(item.options) &&
      item.options.length === 4 &&
      item.options.every((option) => typeof option === 'string' && option.trim().length > 0) &&
      typeof item.answer === 'number' &&
      Number.isInteger(item.answer) &&
      item.answer >= 0 &&
      item.answer < 4 &&
      typeof item.explain === 'string'
    );
  });
}

function pendingOf(value: unknown): Pending | null {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return null;
  const raw = value as Partial<Pending>;
  if (typeof raw.qid !== 'string' || typeof raw.at !== 'number') return null;
  return { qid: raw.qid, at: raw.at };
}

function scoreOf(value: unknown): Score {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) {
    return { correct: 0, total: 0 };
  }
  const raw = value as Partial<Score>;
  const correct = typeof raw.correct === 'number' && Number.isFinite(raw.correct) ? raw.correct : 0;
  const total = typeof raw.total === 'number' && Number.isFinite(raw.total) ? raw.total : 0;
  return { correct: Math.max(0, correct), total: Math.max(0, total) };
}

function planOf(value: unknown): Plan | null {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return null;
  const raw = value as Partial<Plan>;
  if (typeof raw.goal !== 'string' || typeof raw.minutes !== 'number' || typeof raw.at !== 'number') {
    return null;
  }
  return { goal: raw.goal, minutes: raw.minutes, at: raw.at };
}

function wrongOf(value: unknown): WrongRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is WrongRow => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<WrongRow>;
    return (
      typeof item.question === 'string' &&
      typeof item.answer === 'string' &&
      typeof item.at === 'number'
    );
  });
}

function questionId(now: number): string {
  return 'Q' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function renderQuestion(question: Question): string {
  return (
    '题目：' +
    question.question +
    '\n' +
    question.options.map((option, index) => '  ' + String.fromCharCode(65 + index) + '. ' + option).join('\n') +
    '\n发 /答题 A-D。'
  );
}

export const studyFeature: FeatureModule = {
  id: 'study',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const customKey = 'study:bank:' + ctx.conversationId;
    const custom = questionsOf(await ctx.kv.get(customKey));
    const bank = DEFAULT_QUESTIONS.concat(custom);
    const pendingKey = 'study:pending:' + ctx.conversationId + ':' + ctx.senderId;
    const scoreKey = 'study:score:' + ctx.conversationId + ':' + ctx.senderId;
    const wrongKey = 'study:wrong:' + ctx.conversationId + ':' + ctx.senderId;
    const planKey = 'study:plan:' + ctx.conversationId + ':' + ctx.senderId;

    if (name === '出题') {
      const keyword = args.toLowerCase();
      const candidates =
        keyword.length === 0
          ? bank
          : bank.filter((question) => question.question.toLowerCase().includes(keyword));
      if (candidates.length === 0) {
        reply('没有找到包含「' + args + '」的题目。发 /添加题目 建一道。');
        return;
      }
      const question = candidates[Math.floor(Math.random() * candidates.length)]!;
      await ctx.kv.set(pendingKey, { qid: question.id, at: ctx.receivedAt }, { ttlMs: PENDING_TTL_MS });
      reply(renderQuestion(question));
      return;
    }

    if (name === '答题') {
      const pending = pendingOf(await ctx.kv.get(pendingKey));
      if (pending === null) {
        reply('还没有正在做的题。先发 /出题。');
        return;
      }
      const question = bank.find((item) => item.id === pending.qid);
      if (question === undefined) {
        await ctx.kv.delete(pendingKey);
        reply('这道题已经不在题库里了，重新发 /出题。');
        return;
      }
      const raw = args.toUpperCase();
      let index = -1;
      if (/^[A-D]$/.test(raw)) index = raw.charCodeAt(0) - 65;
      if (/^[1-4]$/.test(raw)) index = Number(raw) - 1;
      if (index < 0 || index > 3) {
        reply('用法：/答题 A-D。');
        return;
      }
      const score = scoreOf(await ctx.kv.get(scoreKey));
      score.total += 1;
      const correct = index === question.answer;
      if (correct) score.correct += 1;
      await ctx.kv.set(scoreKey, score, { ttlMs: SCORE_TTL_MS });
      await ctx.kv.delete(pendingKey);
      if (!correct) {
        const wrong = wrongOf(await ctx.kv.get(wrongKey));
        wrong.push({
          question: question.question,
          answer: String.fromCharCode(65 + question.answer) + '. ' + question.options[question.answer]!,
          at: ctx.receivedAt,
        });
        await ctx.kv.set(wrongKey, wrong.slice(-MAX_WRONG), { ttlMs: WRONG_TTL_MS });
      }
      reply(
        (correct ? '答对了。' : '答错了，正确答案是 ' + String.fromCharCode(65 + question.answer) + '。') +
          '\n解析：' +
          question.explain +
          '\n当前成绩：' +
          score.correct +
          '/' +
          score.total,
      );
      return;
    }

    if (name === '添加题目') {
      const managers = managersOf(ctx.feature.config('study'));
      if (!managers.includes(ctx.senderId)) {
        reply('只有配置在 study.managers 里的出题人可以添加题目。');
        return;
      }
      if (custom.length >= MAX_CUSTOM) {
        reply('自定义题库已到 ' + MAX_CUSTOM + ' 道上限，请先清理。');
        return;
      }
      const separator = args.includes('|') ? '|' : args.includes('｜') ? '｜' : '';
      if (separator.length === 0) {
        reply('用法：/添加题目 问题|选项1|选项2|选项3|选项4|正确答案(1-4)|解析。');
        return;
      }
      const parts = args.split(separator).map((part) => part.trim());
      if (parts.length < 6) {
        reply('至少需要：问题、4 个选项、正确答案（1-4）。解析可选。');
        return;
      }
      const question = (parts[0] ?? '').slice(0, MAX_TEXT);
      const options = parts.slice(1, 5).map((part) => part.slice(0, 120));
      const answer = Number(parts[5]);
      const explain = (parts.slice(6).join(separator) || '未填写解析').slice(0, MAX_TEXT);
      if (question.length === 0 || options.some((option) => option.length === 0) || !Number.isInteger(answer) || answer < 1 || answer > 4) {
        reply('问题和 4 个选项不能为空，正确答案必须是 1-4。');
        return;
      }
      const row: Question = {
        id: questionId(ctx.receivedAt),
        question,
        options,
        answer: answer - 1,
        explain,
      };
      custom.push(row);
      await ctx.kv.set(customKey, custom.slice(-MAX_CUSTOM));
      reply('已加入题库 ' + row.id + '：' + row.question + '。发 /出题 抽题。');
      return;
    }

    if (name === '删除题目') {
      const managers = managersOf(ctx.feature.config('study'));
      if (!managers.includes(ctx.senderId)) {
        reply('只有配置在 study.managers 里的出题人可以删除题目。');
        return;
      }
      if (custom.length === 0) {
        reply('自定义题库是空的，没有可删除的题目。');
        return;
      }
      const query = args.trim();
      if (query.length === 0) {
        reply('用法：/删除题目 <题目 ID 或问题关键词>。');
        return;
      }
      const index = custom.findIndex((question) => question.id === query || question.question.includes(query));
      if (index < 0) {
        reply('没有找到匹配的自定义题目：' + query + '。');
        return;
      }
      const [removed] = custom.splice(index, 1);
      await ctx.kv.set(customKey, custom.slice(-MAX_CUSTOM));
      reply('已删除题目 ' + (removed?.id ?? '') + '：' + (removed?.question ?? '') + '。');
      return;
    }

    if (name === '学习计划') {
      const separator = args.includes('|') ? '|' : args.includes('｜') ? '｜' : '';
      if (separator.length === 0) {
        reply('用法：/学习计划 目标|每天分钟数，例如 /学习计划 通过考试|30。');
        return;
      }
      const [goalRaw, minutesRaw] = args.split(separator);
      const goal = (goalRaw ?? '').trim().slice(0, MAX_TEXT);
      const minutes = Number((minutesRaw ?? '').trim());
      if (goal.length === 0 || !Number.isFinite(minutes) || minutes < 5 || minutes > 600) {
        reply('目标不能为空，每天分钟数必须在 5–600 之间。');
        return;
      }
      await ctx.kv.set(
        planKey,
        { goal, minutes: Math.floor(minutes), at: ctx.receivedAt },
        { ttlMs: PLAN_TTL_MS },
      );
      reply('学习计划已记录：' + goal + '，每天 ' + Math.floor(minutes) + ' 分钟。');
      return;
    }

    if (name === '学习进度') {
      const score = scoreOf(await ctx.kv.get(scoreKey));
      const plan = planOf(await ctx.kv.get(planKey));
      const wrong = wrongOf(await ctx.kv.get(wrongKey));
      const lines = [
        plan === null ? '还没有学习计划，发 /学习计划 目标|每天分钟数。' : '目标：' + plan.goal + '，每天 ' + plan.minutes + ' 分钟。',
        '答题：' + score.correct + '/' + score.total + (score.total > 0 ? '（正确率 ' + Math.round((score.correct / score.total) * 100) + '%）' : ''),
        '错题：' + wrong.length + ' 道，发 /错题 查看。',
      ];
      reply(lines.join('\n'));
      return;
    }

    if (name === '错题') {
      const wrong = wrongOf(await ctx.kv.get(wrongKey));
      if (wrong.length === 0) {
        reply('错题本是空的。发 /出题 开始练习。');
        return;
      }
      reply(
        '最近错题：\n' +
          wrong
            .slice(-10)
            .reverse()
            .map((row) => '  · ' + row.question + '\n    正确答案：' + row.answer)
            .join('\n'),
      );
    }
  },
};

export default studyFeature;
