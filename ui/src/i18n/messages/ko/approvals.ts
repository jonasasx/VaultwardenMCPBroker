import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': '요청: {agent}, 항목 "{item}"',
  'approvals.card.fillNote': '값은 브로커가 직접 채워 넣습니다. 에이전트는 값을 볼 수 없습니다.',
  'approvals.card.whatTitle': '요청 내용',
  'approvals.card.expired': '시간이 지났습니다. 에이전트의 요청은 거부됩니다.',
  'approvals.card.timeLeftUrgent': '{time} 남음: 지금 답하지 않으면 에이전트의 요청이 거부됩니다',
  'approvals.card.timeLeft': '{time} 남음',
  'approvals.card.allowOnce': '한 번 허용',
  'approvals.card.deny': '거부',
  'approvals.card.askedByYou': '에이전트에게 이 작업을 시키셨나요? 아니라면 "거부"를 선택하세요.',
  'approvals.card.allowAlways': '항상 허용',
  'approvals.card.allowAlwaysFor': '{target}에 대해 항상 허용',
  'approvals.card.allowAlwaysTitle': '이 에이전트, 이 항목, 이 주소에만 적용',
  'approvals.card.allowAlwaysNote': '이 에이전트, 이 항목, 이 주소에만 적용됩니다. "권한"에서 취소할 수 있습니다.',
  'approvals.card.answeredDeny': '거부함',
  'approvals.card.answeredAlways': '항상 허용함',
  'approvals.card.answeredOnce': '한 번 허용함',
} satisfies Dict;
