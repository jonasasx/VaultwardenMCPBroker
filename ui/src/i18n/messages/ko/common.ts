import type { Dict } from '../../index';

export default {
  'common.close': '닫기',
  'common.cancel': '취소',
  'common.retry': '다시 시도',
  'common.loading': '불러오는 중…',
  'common.expertTitle': '고급 사용자용',
  'common.password.show': '비밀번호 표시',
  'common.password.hide': '비밀번호 숨기기',
  'common.support.copy': '지원용 세부 정보 복사',
  'common.support.copied': '세부 정보를 복사했습니다',
  'common.support.copyFailed': '복사하지 못했습니다. 관리자에게 "{code}"를 알려 주세요.',
  'common.risk.askOnFirstUse.title': '항목을 처음 사용할 때 묻는 절차를 끌까요?',
  'common.risk.askOnFirstUse.text':
    '현재는 사용자가 허용하기 전까지 에이전트가 항목을 사용할 수 없습니다. 이 확인을 끄면 이 컴퓨터의 모든 에이전트가 사용자도 모르는 사이에 보관함의 모든 항목을 사용할 수 있습니다. 여기서 실행되는 모든 에이전트를 신뢰하는 경우에만 끄세요.',
  'common.risk.askOnFirstUse.confirm': '그래도 끄기',
  'common.risk.bindHost.title': '항목 주소에 대한 제한을 끌까요?',
  'common.risk.bindHost.text':
    '현재 브로커는 항목에 지정된 사이트로 가는 네트워크 요청에만 비밀번호를 전달합니다. 이 제한을 끄면 에이전트가 항목의 비밀번호를 본인 소유가 아닌 주소를 포함한 모든 주소로 보낼 수 있습니다. 필요한 이유를 정확히 아는 경우에만 끄세요.',
  'common.risk.bindHost.confirm': '그래도 끄기',
  'common.risk.explain': '본인이 맞는지 확인하려면 아래에 표시된 코드를 입력하세요. 코드는 2분 동안 유효합니다.',
  'common.risk.stale': '이전 코드가 만료되었거나 잘못 입력되었습니다. 새 코드를 표시했습니다.',
  'common.risk.codeLabel': '확인 코드',
  'common.risk.enterCode': '코드를 입력하세요',
  'common.risk.keep': '켜 둔 상태로 유지',
} satisfies Dict;
