import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': '업데이트 방식',
  'updates.policy.auto': '자동으로 설치',
  'updates.policy.notify': '알림만 받기',
  'updates.policy.off': '확인하지 않음',
  'updates.policy.autoHelp': '브로커가 업데이트를 확인하고 서명된 버전을 내려받아, 대기 중인 에이전트 요청이 없을 때 스스로 설치합니다. 그러면 새 코드가 사용자의 확인 없이 실행됩니다. 릴리스 채널을 신뢰할 때만 켜세요.',
  'updates.policy.notifyHelp': '기본값입니다. 브로커가 업데이트를 확인해 알려 주고, 한 번의 클릭으로 설치합니다. 필수 업데이트도 표시만 하며 사용자 없이는 설치하지 않습니다.',
  'updates.policy.offHelp': '브로커가 업데이트를 찾지 않습니다. "지금 확인" 버튼으로 직접 확인할 수 있습니다.',

  // State line
  'updates.status.unchecked': '아직 확인하지 않았습니다.',
  'updates.status.upToDate': '최신 버전입니다.',
  'updates.status.upToDateChecked': '최신 버전입니다. 확인 시각: {date}.',
  'updates.status.available': '버전 {version}을(를) 사용할 수 있습니다.',
  'updates.status.availableChecked': '버전 {version}을(를) 사용할 수 있습니다. 확인 시각: {date}.',
  'updates.status.availableForced': '버전 {version}을(를) 사용할 수 있습니다. 필수 업데이트입니다. 현재 버전은 더 이상 지원되지 않습니다.',
  'updates.status.applying': '버전 {version}(으)로 업데이트하는 중입니다. 브로커가 다시 시작되며 창의 연결이 몇 초 동안 끊깁니다.',
  'updates.status.error': '업데이트를 확인하지 못했습니다.',
  'updates.status.errorChecked': '업데이트를 확인하지 못했습니다. 마지막 시도: {date}.',
  'updates.checking': '업데이트를 확인하는 중…',
  'updates.downloading': '버전 {version}을(를) 내려받고 서명을 확인하는 중…',

  // Result of the last update
  'updates.result.applied': '{date}: 버전 {from}에서 {to}(으)로 업데이트했습니다.',
  'updates.result.rolledBack': '{date}: 버전 {to}(으)로의 업데이트에 실패하여 버전 {from}을(를) 복원했습니다.',
  'updates.result.failed': '{date}: 버전 {to}(으)로의 업데이트에 실패했습니다.',

  // Settings section
  'updates.currentVersion': '설치된 버전',
  'updates.checkNow': '지금 확인',
  'updates.updateNow': '지금 업데이트',
  'updates.waitApprovals': '에이전트 요청에 답하면 버튼을 사용할 수 있습니다.',
  'updates.consent.title': '보관함이 잠깁니다',
  'updates.consent.confirm': '업데이트 후 잠금',
  'updates.consent.text': '비밀번호는 현재 브로커의 메모리에만 보관되어 있습니다. 업데이트 후 브로커가 다시 시작되면서 비밀번호를 잊습니다. 보관함 비밀번호를 다시 입력할 때까지 에이전트는 항목을 사용할 수 없습니다.',

  // Banner on the home page
  'updates.banner.released': '버전 {version}이(가) 출시되었습니다.',
  'updates.banner.forced': '필수 업데이트입니다. 현재 버전은 더 이상 지원되지 않습니다.',
  'updates.banner.install': '브로커가 스스로 설치하지는 않습니다.',
  'updates.banner.open': '설정 열기',
  'updates.banner.installNow': '업데이트 설치',
  'updates.banner.installing': '설치 중…',
} satisfies Dict;
