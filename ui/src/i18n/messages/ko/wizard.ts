import type { Dict } from '../../index';

export default {
  'wizard.title': '브로커 연결',
  'wizard.intro': '브로커를 사용하면 에이전트가 값을 보지 않고도 보관함의 비밀번호를 사용할 수 있습니다. 설정에는 몇 분이 걸립니다.',
  'wizard.stepsLabel': '설정 단계',
  'wizard.step.vault': '보관함과 비밀번호',
  'wizard.step.agents': '에이전트',
  'wizard.stepAnnounce': '{total}단계 중 {step}단계: {name}',

  'wizard.vault.title': '비밀번호 보관함에 로그인',
  'wizard.vault.text': '비밀번호가 저장된 위치를 알려 주고 보관함 비밀번호를 입력하세요. 브로커는 비밀번호를 보내기 전에 주소를 확인합니다.',
  'wizard.vault.submit': '보관함에 로그인',

  'wizard.agents.title': '에이전트 연결',
  'wizard.agents.text': '브로커가 이 컴퓨터에서 찾은 에이전트입니다. 연결된 에이전트는 브로커를 통해 보관함의 항목을 사용할 수 있습니다.',
  'wizard.agents.unlockedDefault': '보관함이 잠금 해제되었습니다.',
  'wizard.agents.noValues': '에이전트에게는 비밀번호가 표시되지 않습니다. 브로커가 직접 채워 넣습니다.',

  'wizard.check.title': '정상 작동 확인',
  'wizard.check.restart': '에이전트를 다시 시작하세요. 완전히 닫았다가 다시 여는 것입니다. 다시 시작하기 전에는 에이전트가 브로커를 인식하지 못합니다.',
  'wizard.check.ask': '에이전트에게 보관함의 비밀번호를 사용하는 작업을 요청해 보세요. 예: "사이트를 열고 보관함에 있는 내 항목으로 로그인해 줘."',
  'wizard.check.approve': '요청이 여기 홈 화면에 표시됩니다. 에이전트가 정확히 무엇을 하려는지 확인한 다음 "한 번 허용"을 누르세요.',
  'wizard.done': '홈으로 이동',
} satisfies Dict;
