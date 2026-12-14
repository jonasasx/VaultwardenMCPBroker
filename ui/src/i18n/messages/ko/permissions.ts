import type { Dict } from '../../index';

export default {
  'permissions.title': '권한',
  'permissions.intro':
    '"항상 허용"으로 답한 내용입니다. 웹사이트의 경우 권한은 하나의 에이전트, 하나의 항목, 하나의 주소에 적용됩니다. 권한을 취소하면 브로커가 다시 묻습니다.',
  'permissions.revoked': '권한을 취소했습니다: {agent}, 항목 "{item}". 다음에 브로커가 다시 묻습니다.',
  'permissions.revokedAll': '모든 권한을 취소했습니다. 다음에는 모든 항목에 대해 브로커가 다시 묻습니다.',
  'permissions.notInLog': '기록에서 찾을 수 없음',
  'permissions.revokeAll': '모두 취소',
  'permissions.empty.title': '"항상" 허용한 항목이 아직 없습니다',
  'permissions.empty.hint': '에이전트가 항목 사용을 요청할 때 "항상 허용"을 선택하면 권한이 여기에 표시됩니다.',
  'permissions.table.aria': '"항상 허용" 권한',
  'permissions.table.agent': '에이전트',
  'permissions.table.item': '항목',
  'permissions.table.scope': '주소 또는 작업',
  'permissions.table.given': '허용한 날짜',
  'permissions.table.lastUsed': '마지막 사용',
  'permissions.table.actions': '작업',
  'permissions.card.given': '허용한 날짜: {date}',
  'permissions.card.lastUsed': '마지막 사용: {date}',
  'permissions.revoke': '취소',
  'permissions.revoking': '취소하는 중…',
  'permissions.revokeAria': '권한 취소: {agent}, {item}',
  'permissions.dialog.title': '모든 권한을 취소할까요?',
  'permissions.dialog.body': '브로커가 "항상 허용" 답변 {count}건을 모두 잊습니다. 에이전트는 모든 항목에 대해 다시 사용자에게 물어야 합니다.',
} satisfies Dict;
