import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': 'リクエスト：{agent}、アイテム「{item}」',
  'approvals.card.fillNote': '値はブローカー自身が入力します。エージェントに値が見えることはありません。',
  'approvals.card.whatTitle': '具体的な内容',
  'approvals.card.expired': '時間切れです。エージェントのリクエストは拒否されます。',
  'approvals.card.timeLeftUrgent': '残り{time}：今すぐ回答しないと、エージェントのリクエストは拒否されます',
  'approvals.card.timeLeft': '残り{time}',
  'approvals.card.allowOnce': '今回のみ許可',
  'approvals.card.deny': '拒否',
  'approvals.card.askedByYou': 'エージェントにこの操作を頼みましたか？ 頼んでいない場合は「拒否」を選んでください。',
  'approvals.card.allowAlways': '常に許可',
  'approvals.card.allowAlwaysFor': '{target}に対して常に許可',
  'approvals.card.allowAlwaysTitle': 'このエージェント、このアイテム、このアドレスのみ',
  'approvals.card.allowAlwaysNote': 'このエージェント、このアイテム、このアドレスにのみ適用されます。「許可」でいつでも取り消せます。',
  'approvals.card.answeredDeny': '拒否しました',
  'approvals.card.answeredAlways': '常に許可しました',
  'approvals.card.answeredOnce': '今回のみ許可しました',
} satisfies Dict;
