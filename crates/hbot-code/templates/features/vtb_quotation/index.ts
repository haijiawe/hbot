// 主播语录：20 条原创虚拟主播口吻短句，不指向任何真实主播。
//
// 不抓取 VTB 语料，也不模仿具体人物的声音、口头禅或身份。
import { reply, type FeatureModule } from 'hbot';

const LINES = [
  '今天的直播就到这里，剩下的时间留给你们自己。',
  '别急着走，先把水喝了。',
  '谢谢你们来，也谢谢你们没有来。',
  '状态不好也没关系，我们下次再好好聊。',
  '刚才那段没唱好，但我确实很努力了。',
  '弹幕慢一点，我眼睛只有两只。',
  '如果今天过得很累，就把这里当成一个歇脚的地方。',
  '不用一直刷礼物，陪我说话就很好。',
  '我不会一直元气满满，但我会尽量真诚。',
  '下播之后记得早点睡，这句话是真心的。',
  '今天的歌单有点偏心，下次换你们点。',
  '有人在听，这件事本身就很珍贵。',
  '我不太会讲大道理，只能陪你待一会儿。',
  '谢谢你的灯牌，也谢谢你的沉默。',
  '偶尔断网、偶尔忘词，都是直播的一部分。',
  '今天没赶上也没关系，回放会留在这里。',
  '别把我当成答案，我最多是一点背景音。',
  '如果这里让你轻松了一点，那今晚就没有白播。',
  '我们不用每天都见，想起的时候来就好。',
  '好了，真的下播了，明天见。',
];

export const vtbQuotationFeature: FeatureModule = {
  id: 'vtb_quotation',
  async onMessage() {
    const line = LINES[Math.floor(Math.random() * LINES.length)] ?? LINES[0];
    if (line === undefined) return;
    reply(line + '\n—— 原创虚拟主播口吻，不指向真实主播');
  },
};

export default vtbQuotationFeature;
