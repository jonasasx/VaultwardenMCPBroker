import type { Dict } from '../../index';

export default {
  'wizard.title': '브로커 연결',
  'wizard.intro': '브로커를 사용하면 에이전트가 값을 보지 않고도 보관함의 비밀번호를 사용할 수 있습니다. 설정에는 몇 분이 걸립니다.',
  'wizard.stepsLabel': '설정 단계',
  'wizard.step.vault': '보관함과 비밀번호',
  'wizard.step.agents': '에이전트',
  'wizard.step.requests': '요청',
  'wizard.stepAnnounce': '{total}단계 중 {step}단계: {name}',

  'wizard.vault.title': '비밀번호 보관함에 로그인',
  'wizard.vault.text': '비밀번호가 저장된 위치를 알려 주고 보관함 비밀번호를 입력하세요. 브로커는 비밀번호를 보내기 전에 주소를 확인합니다.',
  'wizard.vault.submit': '보관함에 로그인',

  'wizard.agents.title': '에이전트 연결',
  'wizard.agents.text': '브로커가 이 컴퓨터에서 찾은 에이전트입니다. 연결된 에이전트는 브로커를 통해 보관함의 항목을 사용할 수 있습니다.',
  'wizard.agents.unlockedDefault': '보관함이 잠금 해제되었습니다.',
  'wizard.agents.noValues': '에이전트에게는 비밀번호가 표시되지 않습니다. 브로커가 직접 채워 넣습니다.',
  'wizard.next': '계속',

  'wizard.check.title': '정상 작동 확인',
  'wizard.check.restart': '에이전트를 다시 시작하세요. 완전히 닫았다가 다시 여는 것입니다. 다시 시작하기 전에는 에이전트가 브로커를 인식하지 못합니다.',
  'wizard.check.ask': '에이전트에게 보관함의 비밀번호를 사용하는 작업을 요청해 보세요. 예: "사이트를 열고 보관함에 있는 내 항목으로 로그인해 줘."',
  'wizard.check.approve': '요청이 여기 홈 화면에 표시됩니다. 에이전트가 정확히 무엇을 하려는지 확인한 다음 "한 번 허용"을 누르세요.',
  'wizard.requests.title': '요청을 어떻게 처리할까요?',
  'wizard.requests.text': '에이전트가 보관함의 비밀번호를 사용하려고 할 때 브로커가 매번 묻거나, 묻지 않고 모두 통과시킬 수 있습니다.',
  'wizard.requests.defaultNotice': '무인 모드가 미리 선택되어 있습니다. 요청에 직접 답하려면 "요청마다 묻기"를 선택하세요.',
  'wizard.requests.group': '요청 처리 방식',
  'wizard.requests.ask': '요청마다 묻기',
  'wizard.requests.askHint': '에이전트가 정확히 무엇을 하려는지 보고 한 번 허용, 항상 허용(사이트 단위), 거부 중에서 답합니다. 나중에 설정에서 바꿀 수 있습니다.',
  'wizard.requests.never': '묻지 않기',
  'wizard.requests.neverHint': '무인 모드: 에이전트가 묻지 않고 비밀을 가져갑니다. 화면 앞에 아무도 없이 에이전트가 실행되는 컴퓨터용입니다. 질문은 언제든 다시 켤 수 있습니다.',
  'wizard.done': '홈으로 이동',
} satisfies Dict;
