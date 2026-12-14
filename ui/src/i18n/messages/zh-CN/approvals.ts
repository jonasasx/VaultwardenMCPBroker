import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': '请求：{agent}，条目“{item}”',
  'approvals.card.fillNote': 'Broker 会自行填入该值，代理始终看不到它。',
  'approvals.card.whatTitle': '具体内容',
  'approvals.card.expired': '时间已到，将拒绝该代理。',
  'approvals.card.timeLeftUrgent': '还剩 {time}：请立即回复，否则将拒绝该代理',
  'approvals.card.timeLeft': '还剩 {time}',
  'approvals.card.allowOnce': '仅允许一次',
  'approvals.card.deny': '拒绝',
  'approvals.card.askedByYou': '是您让代理这样做的吗？如果不是，请选择“拒绝”。',
  'approvals.card.allowAlways': '始终允许',
  'approvals.card.allowAlwaysFor': '始终允许 {target}',
  'approvals.card.allowAlwaysTitle': '仅限此代理、此条目和此地址',
  'approvals.card.allowAlwaysNote': '仅适用于此代理、此条目和此地址。您可以在“权限”中撤销。',
  'approvals.card.answeredDeny': '已拒绝',
  'approvals.card.answeredAlways': '已始终允许',
  'approvals.card.answeredOnce': '已允许一次',
} satisfies Dict;
