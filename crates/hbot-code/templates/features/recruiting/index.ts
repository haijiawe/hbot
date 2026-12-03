// 招聘与面试：职位、候选人、面试日程、评分反馈与招聘漏斗。
//
// 只做会话内招聘台账：不接招聘网站、不自动发 offer、不替面试官做录用决定。
// 发布/关闭职位、安排面试、推进阶段和删除候选人的动作只允许 `recruiting.managers`；
// 面试反馈允许管理员或被安排的面试官填写。所有数据写本地 KV，TTL 30 天。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_JOBS = 50;
const MAX_CANDIDATES = 300;
const MAX_TEXT_CHARS = 300;
const MAX_NAME_CHARS = 60;

type JobStatus = 'open' | 'closed';
type Stage = 'new' | 'screening' | 'interview' | 'offer' | 'hired' | 'rejected';
type InterviewResult = 'pass' | 'reject' | 'hold';

interface Job {
  id: string;
  title: string;
  dept: string;
  requirements: string;
  status: JobStatus;
  createdAt: number;
}

interface Candidate {
  id: string;
  name: string;
  jobId: string;
  source: string;
  contact: string;
  stage: Stage;
  score?: number;
  feedback?: string;
  result?: InterviewResult;
  interviewAt?: string;
  interviewer?: string;
  createdAt: number;
  updatedAt: number;
}

const STAGES: Array<{ stage: Stage; label: string }> = [
  { stage: 'new', label: '新候选人' },
  { stage: 'screening', label: '筛选中' },
  { stage: 'interview', label: '面试中' },
  { stage: 'offer', label: '已发 Offer' },
  { stage: 'hired', label: '已入职' },
  { stage: 'rejected', label: '已淘汰' },
];

const STAGE_ALIASES: Record<string, Stage> = {
  new: 'new',
  新候选人: 'new',
  新简历: 'new',
  screening: 'screening',
  筛选: 'screening',
  筛选中: 'screening',
  interview: 'interview',
  面试: 'interview',
  面试中: 'interview',
  offer: 'offer',
  已发offer: 'offer',
  发offer: 'offer',
  hired: 'hired',
  已入职: 'hired',
  入职: 'hired',
  rejected: 'rejected',
  已淘汰: 'rejected',
  淘汰: 'rejected',
};

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function jobsOf(value: unknown): Job[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Job => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Job>;
    return (
      typeof item.id === 'string' &&
      typeof item.title === 'string' &&
      typeof item.dept === 'string' &&
      typeof item.requirements === 'string' &&
      (item.status === 'open' || item.status === 'closed') &&
      typeof item.createdAt === 'number'
    );
  });
}

function candidatesOf(value: unknown): Candidate[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Candidate => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Candidate>;
    return (
      typeof item.id === 'string' &&
      typeof item.name === 'string' &&
      typeof item.jobId === 'string' &&
      typeof item.source === 'string' &&
      typeof item.contact === 'string' &&
      isStage(item.stage) &&
      typeof item.createdAt === 'number' &&
      typeof item.updatedAt === 'number'
    );
  });
}

function isStage(value: unknown): value is Stage {
  return (
    value === 'new' ||
    value === 'screening' ||
    value === 'interview' ||
    value === 'offer' ||
    value === 'hired' ||
    value === 'rejected'
  );
}

function parseStage(value: string): Stage | null {
  return STAGE_ALIASES[value.trim().toLowerCase()] ?? STAGE_ALIASES[value.trim()] ?? null;
}

function parseResult(value: string): InterviewResult | null {
  const normalized = value.trim().toLowerCase();
  if (normalized === 'pass' || normalized === '通过') return 'pass';
  if (normalized === 'reject' || normalized === '淘汰') return 'reject';
  if (normalized === 'hold' || normalized === '待定') return 'hold';
  return null;
}

function stageLabel(stage: Stage): string {
  const found = STAGES.find((row) => row.stage === stage);
  return found === undefined ? stage : found.label;
}

function resultLabel(result: InterviewResult): string {
  if (result === 'pass') return '通过';
  if (result === 'reject') return '淘汰';
  return '待定';
}

function splitFields(args: string): string[] {
  return args.replace(/｜/g, '|').split('|').map((part) => part.trim());
}

function jobId(now: number): string {
  return 'J' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 4).toUpperCase();
}

function candidateId(now: number): string {
  return 'R' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function findJob(jobs: Job[], id: string): Job | undefined {
  const wanted = id.trim().toUpperCase();
  return jobs.find((job) => job.id.toUpperCase() === wanted);
}

function findCandidate(candidates: Candidate[], id: string): Candidate | undefined {
  const wanted = id.trim().toUpperCase();
  return candidates.find((candidate) => candidate.id.toUpperCase() === wanted);
}

function scheduleValid(value: string): boolean {
  const matched = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2})$/.exec(value);
  if (matched === null) return false;
  const year = Number(matched[1]);
  const month = Number(matched[2]);
  const day = Number(matched[3]);
  const hour = Number(matched[4]);
  const minute = Number(matched[5]);
  const date = new Date(Date.UTC(year, month - 1, day, hour, minute));
  return (
    date.getUTCFullYear() === year &&
    date.getUTCMonth() === month - 1 &&
    date.getUTCDate() === day &&
    date.getUTCHours() === hour &&
    date.getUTCMinutes() === minute
  );
}

function jobLine(job: Job): string {
  return '  ' + job.id + ' [' + (job.status === 'open' ? '招聘中' : '已关闭') + '] ' + job.title + '｜' + job.dept;
}

function candidateLine(candidate: Candidate, jobs: Job[]): string {
  const job = findJob(jobs, candidate.jobId);
  return (
    '  ' +
    candidate.id +
    ' [' +
    stageLabel(candidate.stage) +
    '] ' +
    candidate.name +
    '｜' +
    (job === undefined ? candidate.jobId : job.title) +
    '｜' +
    candidate.source
  );
}

export const recruitingFeature: FeatureModule = {
  id: 'recruiting',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const jobsKey = 'recruiting:jobs:' + ctx.conversationId;
    const candidatesKey = 'recruiting:candidates:' + ctx.conversationId;
    const jobs = jobsOf(await ctx.kv.get(jobsKey));
    const candidates = candidatesOf(await ctx.kv.get(candidatesKey));
    const managers = managersOf(ctx.feature.config('recruiting'));
    const manager = managers.includes(ctx.senderId);

    async function saveJobs(next: Job[]): Promise<void> {
      await ctx.kv.set(jobsKey, next.slice(-MAX_JOBS), { ttlMs: TTL_MS });
    }

    async function saveCandidates(next: Candidate[]): Promise<void> {
      await ctx.kv.set(candidatesKey, next.slice(-MAX_CANDIDATES), { ttlMs: TTL_MS });
    }

    if (name === '职位列表') {
      if (jobs.length === 0) {
        reply('还没有职位。招聘管理员发 /发布职位 <名称>|<部门>|<要求>。');
        return;
      }
      const open = jobs.filter((job) => job.status === 'open').length;
      const lines = jobs.slice(-20).reverse().map(jobLine);
      reply('职位 ' + jobs.length + ' 个（招聘中 ' + open + '）：\n' + lines.join('\n'));
      return;
    }

    if (name === '发布职位') {
      if (!manager) {
        reply('只有配置在 recruiting.managers 里的招聘管理员可以发布职位。');
        return;
      }
      const parts = splitFields(args);
      const title = (parts[0] ?? '').slice(0, MAX_NAME_CHARS);
      if (title.length === 0) {
        reply('用法：/发布职位 <名称>|<部门>|<要求>。');
        return;
      }
      if (jobs.length >= MAX_JOBS) {
        reply('职位已到 ' + MAX_JOBS + ' 个上限，先关闭旧职位。');
        return;
      }
      const job: Job = {
        id: jobId(ctx.receivedAt),
        title,
        dept: (parts[1] ?? '未填写部门').slice(0, MAX_NAME_CHARS) || '未填写部门',
        requirements: (parts[2] ?? '未填写要求').slice(0, MAX_TEXT_CHARS) || '未填写要求',
        status: 'open',
        createdAt: ctx.receivedAt,
      };
      jobs.push(job);
      await saveJobs(jobs);
      reply('已发布职位 ' + job.id + '：' + job.title + '（' + job.dept + '）。');
      return;
    }

    if (name === '关闭职位') {
      if (!manager) {
        reply('只有配置在 recruiting.managers 里的招聘管理员可以关闭职位。');
        return;
      }
      const job = findJob(jobs, args.split(/\s+/)[0] ?? '');
      if (job === undefined) {
        reply('没有找到这个职位 ID。');
        return;
      }
      job.status = 'closed';
      await saveJobs(jobs);
      reply('已关闭职位 ' + job.id + '：' + job.title + '。');
      return;
    }

    if (name === '新增候选人') {
      const parts = splitFields(args);
      const candidateName = (parts[0] ?? '').slice(0, MAX_NAME_CHARS);
      const job = findJob(jobs, parts[1] ?? '');
      if (candidateName.length === 0 || job === undefined) {
        reply('用法：/新增候选人 <姓名>|<职位ID>|<来源>|<联系方式>。先发 /职位列表 看职位 ID。');
        return;
      }
      if (job.status !== 'open') {
        reply('职位 ' + job.id + ' 已关闭，不能新增候选人。');
        return;
      }
      if (candidates.length >= MAX_CANDIDATES) {
        reply('候选人已到 ' + MAX_CANDIDATES + ' 条上限，先删除旧记录。');
        return;
      }
      const candidate: Candidate = {
        id: candidateId(ctx.receivedAt),
        name: candidateName,
        jobId: job.id,
        source: (parts[2] ?? '未知来源').slice(0, MAX_TEXT_CHARS) || '未知来源',
        contact: (parts[3] ?? '未填写联系方式').slice(0, MAX_TEXT_CHARS) || '未填写联系方式',
        stage: 'new',
        createdAt: ctx.receivedAt,
        updatedAt: ctx.receivedAt,
      };
      candidates.push(candidate);
      await saveCandidates(candidates);
      reply('已添加候选人 ' + candidate.id + '：' + candidate.name + '，应聘 ' + job.title + '。');
      return;
    }

    if (name === '候选人列表') {
      const jobFilter = args.length > 0 ? findJob(jobs, args.split(/\s+/)[0] ?? '') : undefined;
      const rows = jobFilter === undefined ? candidates : candidates.filter((candidate) => candidate.jobId === jobFilter.id);
      if (rows.length === 0) {
        reply(jobFilter === undefined ? '还没有候选人。' : '这个职位下还没有候选人。');
        return;
      }
      const lines = rows.slice(-20).reverse().map((candidate) => candidateLine(candidate, jobs));
      reply('候选人 ' + rows.length + ' 条：\n' + lines.join('\n'));
      return;
    }

    if (name === '候选人详情') {
      const candidate = findCandidate(candidates, args.split(/\s+/)[0] ?? '');
      if (candidate === undefined) {
        reply('没有找到这个候选人 ID。');
        return;
      }
      const job = findJob(jobs, candidate.jobId);
      reply(
        '候选人 ' +
          candidate.id +
          '\n姓名：' +
          candidate.name +
          '\n职位：' +
          (job === undefined ? candidate.jobId : job.title) +
          '\n来源：' +
          candidate.source +
          '\n联系方式：' +
          candidate.contact +
          '\n阶段：' +
          stageLabel(candidate.stage) +
          (candidate.interviewAt === undefined ? '' : '\n面试：' + candidate.interviewAt + '｜' + (candidate.interviewer ?? '')) +
          (candidate.score === undefined ? '' : '\n评分：' + candidate.score + '/5') +
          (candidate.result === undefined ? '' : '\n面试结果：' + resultLabel(candidate.result)) +
          (candidate.feedback === undefined ? '' : '\n评语：' + candidate.feedback),
      );
      return;
    }

    if (name === '安排面试') {
      if (!manager) {
        reply('只有配置在 recruiting.managers 里的招聘管理员可以安排面试。');
        return;
      }
      const parts = splitFields(args);
      const candidate = findCandidate(candidates, parts[0] ?? '');
      if (candidate === undefined) {
        reply('没有找到这个候选人 ID。');
        return;
      }
      const when = parts[1] ?? '';
      if (!scheduleValid(when)) {
        reply('面试时间格式应为 YYYY-MM-DD HH:mm，例如 2026-12-06 14:00。');
        return;
      }
      const interviewer = (parts[2] ?? '').slice(0, MAX_NAME_CHARS);
      if (interviewer.length === 0) {
        reply('用法：/安排面试 <候选人ID>|<YYYY-MM-DD HH:mm>|<面试官>。');
        return;
      }
      candidate.interviewAt = when;
      candidate.interviewer = interviewer;
      candidate.stage = 'interview';
      candidate.updatedAt = ctx.receivedAt;
      await saveCandidates(candidates);
      reply('已安排 ' + candidate.id + ' 在 ' + when + ' 面试，面试官 ' + interviewer + '。');
      return;
    }

    if (name === '面试反馈') {
      const parts = splitFields(args);
      const candidate = findCandidate(candidates, parts[0] ?? '');
      if (candidate === undefined) {
        reply('没有找到这个候选人 ID。');
        return;
      }
      if (!manager && candidate.interviewer !== ctx.senderId) {
        reply('只有招聘管理员或被安排的面试官可以填写面试反馈。');
        return;
      }
      const result = parseResult(parts[1] ?? '');
      const score = Number(parts[2] ?? '');
      if (result === null || !Number.isInteger(score) || score < 1 || score > 5) {
        reply('用法：/面试反馈 <候选人ID>|<通过|淘汰|待定>|<1-5 分>|<评语>。');
        return;
      }
      candidate.result = result;
      candidate.score = score;
      candidate.feedback = (parts[3] ?? '').slice(0, MAX_TEXT_CHARS);
      if (result === 'pass') {
        candidate.stage = 'offer';
      } else if (result === 'reject') {
        candidate.stage = 'rejected';
      } else {
        candidate.stage = 'interview';
      }
      candidate.updatedAt = ctx.receivedAt;
      await saveCandidates(candidates);
      reply(
        '已记录 ' +
          candidate.id +
          ' 面试反馈：' +
          resultLabel(result) +
          '，' +
          score +
          ' 分，当前阶段 ' +
          stageLabel(candidate.stage) +
          '。',
      );
      return;
    }

    if (name === '推进候选人') {
      if (!manager) {
        reply('只有配置在 recruiting.managers 里的招聘管理员可以推进候选人。');
        return;
      }
      const parts = splitFields(args);
      const candidate = findCandidate(candidates, parts[0] ?? '');
      if (candidate === undefined) {
        reply('没有找到这个候选人 ID。');
        return;
      }
      const stage = parseStage(parts[1] ?? '');
      if (stage === null) {
        reply('阶段可用：新候选人 / 筛选中 / 面试中 / 已发 Offer / 已入职 / 已淘汰。');
        return;
      }
      candidate.stage = stage;
      candidate.updatedAt = ctx.receivedAt;
      await saveCandidates(candidates);
      reply('已把 ' + candidate.id + ' 推进到：' + stageLabel(stage) + '。');
      return;
    }

    if (name === '招聘漏斗') {
      if (jobs.length === 0 && candidates.length === 0) {
        reply('还没有招聘数据。先 /发布职位 和 /新增候选人。');
        return;
      }
      const openJobs = jobs.filter((job) => job.status === 'open').length;
      const counts = STAGES.map((row) => {
        const count = candidates.filter((candidate) => candidate.stage === row.stage).length;
        return row.label + ' ' + count;
      });
      const hired = candidates.filter((candidate) => candidate.stage === 'hired').length;
      const rejected = candidates.filter((candidate) => candidate.stage === 'rejected').length;
      const conversion = candidates.length === 0 ? 0 : (hired / candidates.length) * 100;
      reply(
        '招聘漏斗：\n' +
          '职位 ' +
          jobs.length +
          ' 个（招聘中 ' +
          openJobs +
          '）｜候选人 ' +
          candidates.length +
          '\n' +
          counts.join('｜') +
          '\n入职 ' +
          hired +
          '，淘汰 ' +
          rejected +
          '，入职率 ' +
          conversion.toFixed(1) +
          '%。',
      );
      return;
    }

    if (name === '面试日程') {
      const upcoming = candidates
        .filter(
          (candidate) =>
            candidate.interviewAt !== undefined &&
            candidate.stage !== 'hired' &&
            candidate.stage !== 'rejected',
        )
        .sort((left, right) => (left.interviewAt ?? '').localeCompare(right.interviewAt ?? ''));
      if (upcoming.length === 0) {
        reply('还没有待进行的面试。招聘管理员发 /安排面试。');
        return;
      }
      const lines = upcoming.slice(0, 20).map((candidate) => {
        const job = findJob(jobs, candidate.jobId);
        return (
          '  ' +
          (candidate.interviewAt ?? '') +
          '｜' +
          candidate.name +
          '｜' +
          (job === undefined ? candidate.jobId : job.title) +
          '｜面试官 ' +
          (candidate.interviewer ?? '未填')
        );
      });
      reply('面试日程 ' + upcoming.length + ' 场：\n' + lines.join('\n'));
      return;
    }

    if (name === '删除候选人') {
      if (!manager) {
        reply('只有配置在 recruiting.managers 里的招聘管理员可以删除候选人。');
        return;
      }
      const id = args.split(/\s+/)[0] ?? '';
      const index = candidates.findIndex((candidate) => candidate.id.toUpperCase() === id.toUpperCase());
      if (index < 0) {
        reply('没有找到这个候选人 ID。');
        return;
      }
      const [removed] = candidates.splice(index, 1);
      await saveCandidates(candidates);
      reply('已删除候选人 ' + (removed?.id ?? id) + '。');
      return;
    }
  },
};

export default recruitingFeature;
