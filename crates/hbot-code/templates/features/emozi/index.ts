// 颜文字：固定情绪到颜文字的文本映射，不生成图片。
//
// 没有参数时随机取一个；有参数时按关键词匹配，找不到就列出可用情绪。
import { reply, type FeatureModule } from 'hbot';

interface Face {
  keys: string[];
  face: string;
}

const FACES: Face[] = [
  { keys: ['开心', '高兴', '快乐'], face: '(＾▽＾)' },
  { keys: ['难过', '伤心', '委屈'], face: '(；ω；)' },
  { keys: ['无语', '无奈'], face: '(￣▽￣)' },
  { keys: ['得意', '骄傲'], face: '(￣︶￣)' },
  { keys: ['生气', '愤怒'], face: '(＃`Д´)' },
  { keys: ['惊讶', '震惊'], face: '(・口・)' },
  { keys: ['害羞', '不好意思'], face: '(⁄ ⁄•⁄ω⁄•⁄ ⁄)' },
  { keys: ['困', '累'], face: '(´-ω-`)' },
  { keys: ['饿', '想吃'], face: '(๑´ㅂ`๑)' },
  { keys: ['加油', '努力'], face: '(๑•̀ㅂ•́)و' },
  { keys: ['鼓掌', '恭喜'], face: 'ヽ(°〇°)ﾉ' },
  { keys: ['疑问', '为什么'], face: '(・_・;)' },
  { keys: ['开心到飞起', '起飞'], face: 'ヽ(≧∀≦)ﾉ' },
  { keys: ['抱抱', '安慰'], face: '(づ｡◕‿‿◕｡)づ' },
];

export const emoziFeature: FeatureModule = {
  id: 'emozi',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      const random = FACES[Math.floor(Math.random() * FACES.length)] ?? FACES[0];
      if (random === undefined) return;
      reply(random.face + '（' + random.keys[0] + '）');
      return;
    }

    const hit = FACES.find(
      (item) => item.keys.some((key) => key.includes(query) || query.includes(key)),
    );
    if (hit === undefined) {
      reply('没有找到这个情绪。可用：' + FACES.map((item) => item.keys[0]).join(' / '));
      return;
    }
    reply(hit.face + '（' + hit.keys[0] + '）');
  },
};

export default emoziFeature;
