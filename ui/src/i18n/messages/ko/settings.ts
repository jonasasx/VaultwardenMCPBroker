import type { Dict } from '../../index';

export default {
  'settings.title': '설정',
  'settings.byAgentNotice': '이 창은 에이전트 프로세스가 열었으므로 여기서는 보호 설정을 변경할 수 없습니다. 창을 닫고 시작 메뉴에서 "Vaultwarden MCP Broker"를 여세요.',

  'settings.vault.title': '보관함',
  'settings.vault.description': '브로커가 에이전트에게 사용할 비밀번호와 토큰을 가져오는 곳입니다.',
  'settings.vault.serverLabel': '보관함 주소',
  'settings.vault.serverHint': '예: https://vault.example.com',
  'settings.vault.serverHelpLabel': '보관함 주소는 어디서 찾을 수 있나요?',
  'settings.vault.serverHelp': '관리자가 주소를 알려 주었거나 보관함 초대장에 적혀 있습니다. 주소가 없다면 관리자에게 문의하세요.',
  'settings.vault.emailLabel': '계정 이메일',
  'settings.vault.lockFirst':
    '주소나 이메일을 변경하려면 먼저 보관함을 잠그세요. 브로커가 비밀번호를 잊으므로 다시 입력하기 전까지 에이전트는 항목을 사용할 수 없습니다.',
  'settings.vault.lockNow': '지금 잠금',
  'settings.vault.save': '저장',
  'settings.vault.saved': '보관함을 저장했습니다. 사용하려면 홈에서 잠금을 해제하세요.',
  'settings.vault.locked': '보관함이 잠겨 있습니다. 계속하려면 홈에서 보관함 비밀번호를 입력하세요.',
  'settings.vault.changeTitle': '비밀번호가 다른 주소로 전송됩니다',
  'settings.vault.changeConfirm': '주소 변경',
  'settings.vault.changeBody':
    '보관함 주소를 변경하고 있습니다. 보관함 비밀번호가 "{oldServer}" 대신 "{newServer}"(으)로 전송됩니다. 관리자에게서 이 주소를 받은 경우에만 계속하세요.',

  'settings.protection.title': '비밀번호와 보호',
  'settings.protection.description': '브로커가 비밀번호를 묻지 않는 기간과, 에이전트가 사용자의 허락을 받아야 하는 경우를 설정합니다.',
  'settings.protection.retentionLabel': '기본 비밀번호 기억 기간',
  'settings.protection.askLabel': '항목을 처음 사용할 때 묻기',
  'settings.protection.askHint':
    '에이전트가 항목을 처음 사용하기 전에 브로커가 먼저 묻습니다. 요청 주소가 항목의 주소와 일치하는 사이트에는 묻지 않습니다. 비밀번호는 해당 주소로만 전송되기 때문입니다.',
  'settings.protection.bindLabel': '항목의 주소에 연결',
  'settings.protection.bindHint': '비밀번호는 항목에 지정된 사이트로만 네트워크를 통해 전송됩니다.',
  'settings.protection.idleLabel': '사용하지 않으면 잠금',
  'settings.protection.idleHint': '선택한 시간 동안 에이전트가 항목을 사용하지 않으면 보관함이 잠깁니다.',
  'settings.protection.policyInvalid': '관리자 제한 파일이 손상되었습니다. 당분간 "컴퓨터를 다시 시작할 때까지"만 선택할 수 있습니다.',
  'settings.unattended.title': '무인 모드',
  'settings.unattended.description': '화면 앞에 아무도 없이 에이전트가 실행되는 컴퓨터용입니다. 에이전트가 묻지 않고 비밀번호와 토큰을 가져갑니다.',
  'settings.unattended.stateOff': '질문이 켜져 있습니다. 모든 요청에 직접 답합니다.',
  'settings.unattended.stateOn': '무인 모드가 켜져 있습니다. 에이전트가 묻지 않고 비밀을 가져갑니다.',
  'settings.unattended.endsAt': '{time}에 끝나며, 그 후에는 질문이 저절로 돌아옵니다.',
  'settings.unattended.endsNever': '끌 때까지 계속 켜져 있습니다.',
  'settings.unattended.risk':
    '모든 에이전트와 에이전트가 읽는 모든 것(웹 페이지, 파일, 메시지를 통한 프롬프트 인젝션)이 보관함에 있는 모든 비밀을 꺼낼 수 있습니다. 나중에 활동 기록에서만 확인할 수 있습니다. 그대로 유지되는 것: 보관함이 잠금 해제되어 있어야 하고, 항목이 존재해야 하며, 주소가 있는 항목은 그 주소로만 전달되고, 비밀번호는 에이전트가 보는 출력에서 계속 가려집니다.',
  'settings.unattended.durationLabel': '기간',
  'settings.unattended.duration.1h': '1시간',
  'settings.unattended.duration.24h': '24시간',
  'settings.unattended.duration.7d': '7일',
  'settings.unattended.duration.forever': '내가 끌 때까지',
  'settings.unattended.turnOn': '무인 모드 켜기…',
  'settings.unattended.turnOff': '질문 다시 켜기',
  'settings.unattended.turnedOff': '질문이 다시 켜졌습니다.',
  'settings.unattended.turnedOn': '무인 모드가 켜졌습니다.',

  'settings.signal.title': '새 요청 알림',
  'settings.signal.description':
    '창이 닫혀 있으면 브로커가 Windows 알림 "에이전트가 답변을 기다리고 있습니다"를 직접 표시합니다. 여기서는 창 탭이 열려 있는 동안의 알림을 설정합니다.',
  'settings.signal.soundLabel': '새 요청 시 소리',
  'settings.signal.soundHint': '짧은 비프음 두 번.',
  'settings.signal.notifyLabel': '브라우저 알림',
  'settings.signal.notifyHintDenied': '브라우저가 이 페이지의 알림을 차단했습니다. 사이트 설정에서 알림을 허용하세요.',
  'settings.signal.notifyHint': '탭이 보이지 않을 때 표시됩니다. 브라우저가 권한을 물어봅니다.',
  'settings.signal.unsupported': '이 브라우저는 알림을 표시할 수 없습니다.',
  'settings.signal.denied': '브라우저에서 알림을 허용하지 않았습니다. 주소 표시줄의 사이트 설정에서 이 페이지의 알림을 허용한 다음 이 옵션을 다시 켜세요.',

  'settings.agents.title': '에이전트',
  'settings.agents.description': '이 컴퓨터의 에이전트 중 브로커에 연결된 에이전트입니다.',
  'settings.wrap.title': '에이전트 브라우저의 비밀번호 입력 보호',
  'settings.wrap.description':
    '에이전트가 브라우저를 제어하는 경우 브로커가 에이전트에게 값을 보여 주지 않고 페이지에 비밀번호를 직접 채워 넣을 수 있습니다. 에이전트는 다시 시작한 후에 변경 사항을 반영합니다.',
  'settings.updates.title': '업데이트',
  'settings.updates.description': '브로커의 새 버전에는 개발자의 서명이 있으며 서명되지 않은 파일은 설치하지 않습니다. 기본적으로는 새 버전이 나왔다고 알려 주기만 하며 설치는 직접 합니다.',
  'settings.updates.policySaved': '업데이트 방식을 저장했습니다.',

  'settings.about.title': '정보',
  'settings.about.version': '버전',
  'settings.about.connected': '연결된 에이전트',
  'settings.about.found': '이 컴퓨터에서 발견됨',
  'settings.about.foundNone': '발견된 항목 없음',
  'settings.about.limit': '관리자 제한',
  'settings.about.limitDays': {
    other: '비밀번호는 최대 {count}일까지만 기억할 수 있습니다',
  },
  'settings.about.limitSession': '비밀번호는 브로커가 다시 시작될 때까지만 기억됩니다',
  'settings.expert.address': '창 주소: {address}. 창은 이 컴퓨터에서만 사용할 수 있으며 세션은 탭의 메모리에 유지됩니다.',
  'settings.expert.commands':
    '명령줄에서 창 열기: {open}. 상태: {status}. 잠금: {lock}.',
  'settings.expert.keyStore':
    '브로커는 비밀번호가 아니라 암호화된 접근 키를 시스템의 보호된 키 저장소에 보관합니다. 키의 유효 기간은 위에서 설정합니다.',

  'settings.language.title': '언어',
  'settings.language.description': '이 창에서 사용하는 언어입니다. 선택은 브로커에 저장되므로 다른 창에서도 같은 언어를 사용합니다.',
  'settings.language.group': '인터페이스 언어',
  'settings.language.system': '시스템 기본값',
  'settings.language.systemNow': '현재 {language}',
  'settings.verifyUnavailable':
    '시스템 확인이 켜져 있지만 이 컴퓨터는 화면에서 확인을 요청할 수 없으므로 보호 수준을 낮추는 변경과 에이전트를 허용하는 답변은 여기서 거부됩니다.',
  'settings.verification.title':
    '운영 체제 확인',
  'settings.verification.description':
    '선택적인 엄격 모드입니다. 켜면 저장된 로그인이 브로커 밖으로 나가기 전, 보호 수준을 낮추기 전, 에이전트를 허용하기 전에 운영 체제가 이 컴퓨터 화면에서 확인합니다.',
  'settings.verification.label':
    '화면에서 확인하기',
  'settings.verification.hint':
    '기본값은 꺼짐입니다. 브로커는 이 컴퓨터에 로그인한 사람을 신뢰합니다. 시스템은 PIN, 지문 또는 계정 비밀번호로 확인합니다.',
  'settings.verification.limits':
    '선택적인 추가 보호입니다. 이 컴퓨터에서 같은 사용자의 프로세스는 저장된 로그인을 어차피 읽을 수 있고, 이 모드가 꺼져 있는 동안에는 사용자 권한으로 실행되는 에이전트도 이 설정을 바꿀 수 있습니다. 관리되는 컴퓨터에서는 사용자를 분리하거나 컨테이너를 쓰는 편이 더 안전합니다.',
  'settings.verification.pinned':
    '관리자가 이 확인을 요구하므로 여기서는 끌 수 없습니다.',
  'settings.verification.turnedOn':
    '시스템 확인을 켰습니다.',
  'settings.verification.turnedOff':
    '시스템 확인을 껐습니다.',
} satisfies Dict;
