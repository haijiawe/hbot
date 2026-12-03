// MIDI 作曲：直接生成 SMF（Standard MIDI File）二进制，写进项目再发文件。
//
// 原 ZeroBot `midicreate` 依赖本机 `timidity` 把 MIDI 转 WAV；这里不做转码，
// 发的是标准 .mid，任何 MIDI 播放器都能打开。`ctx.files.writeBytes` 是二进制写，
// 不会把 NUL 截断。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

function base64(bytes: number[]): string {
  let output = '';
  for (let index = 0; index < bytes.length; index += 3) {
    const first = bytes[index] as number;
    const second = index + 1 < bytes.length ? (bytes[index + 1] as number) : 0;
    const third = index + 2 < bytes.length ? (bytes[index + 2] as number) : 0;
    const value = (first << 16) | (second << 8) | third;
    output += ALPHABET[(value >> 18) & 63];
    output += ALPHABET[(value >> 12) & 63];
    output += index + 1 < bytes.length ? ALPHABET[(value >> 6) & 63] : '=';
    output += index + 2 < bytes.length ? ALPHABET[value & 63] : '=';
  }
  return output;
}

function varLen(value: number): number[] {
  let buffer = value & 0x7f;
  const output: number[] = [];
  while ((value >>= 7) > 0) {
    buffer <<= 8;
    buffer |= (value & 0x7f) | 0x80;
  }
  for (;;) {
    output.push(buffer & 0xff);
    if ((buffer & 0x80) === 0) break;
    buffer >>= 8;
  }
  return output;
}

function u32(value: number): number[] {
  return [(value >>> 24) & 0xff, (value >>> 16) & 0xff, (value >>> 8) & 0xff, value & 0xff];
}

function u16(value: number): number[] {
  return [(value >>> 8) & 0xff, value & 0xff];
}

function buildMidi(notes: number[]): number[] {
  const track: number[] = [];
  // tempo: 120 BPM = 500000 µs/quarter
  track.push(0x00, 0xff, 0x51, 0x03, 0x07, 0xa1, 0x20);
  // program change: acoustic grand piano
  track.push(0x00, 0xc0, 0x00);
  for (const note of notes) {
    track.push(...varLen(0), 0x90, note & 0x7f, 0x64);
    track.push(...varLen(90), 0x80, note & 0x7f, 0x00);
    track.push(...varLen(6));
  }
  track.push(0x00, 0xff, 0x2f, 0x00);

  const header = [0x4d, 0x54, 0x68, 0x64, ...u32(6), ...u16(0), ...u16(1), ...u16(96)];
  const trackHeader = [0x4d, 0x54, 0x72, 0x6b, ...u32(track.length)];
  return [...header, ...trackHeader, ...track];
}

export const midiCreateFeature: FeatureModule = {
  id: 'midicreate',
  async onMessage(ctx: MessageCtx) {
    const argument = (ctx.command?.args ?? '').trim();
    const scale = [60, 62, 64, 67, 69, 67, 64, 62];
    const notes: number[] = [];
    for (let index = 0; index < 16; index += 1) {
      const base = scale[index % scale.length] as number;
      notes.push(base + (argument === '高' ? 12 : 0));
    }

    const bytes = buildMidi(notes);
    const path = 'data/midi/' + Date.now() + '.mid';
    try {
      await ctx.files.writeBytes(path, base64(bytes));
    } catch (error) {
      ctx.log('midicreate 写文件失败：' + String(error));
      reply('生成 MIDI 失败：需要 capabilities.files.write；宿主没装文件后端时也会报 HBOT_FILE_UNAVAILABLE。');
      return;
    }
    try {
      await ctx.sendFile(ctx.conversationId, path);
    } catch (error) {
      ctx.log('midicreate 发送失败：' + String(error));
      reply('MIDI 已写进项目（' + path + '），但发送失败：检查 capabilities.send。');
    }
  },
};

export default midiCreateFeature;
