import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': '홈',
  'home.pending.title': '결정을 기다리는 요청',
  'home.pending.emptyTitle': '답변을 기다리는 요청이 없습니다',
  'home.pending.emptyText': '에이전트가 보관함의 항목을 필요로 하면 요청이 여기에 표시되고 창이 자동으로 열립니다.',
  'home.recent.title': '최근 활동',
  'home.recent.viewAll': '전체 기록',
  'home.recent.emptyTitle': '아직 활동이 없습니다',
  'home.recent.emptyText': '에이전트의 항목 요청과 사용자의 답변이 여기에 표시됩니다.',

  // Status card: unlocked
  'home.status.until.date': '{date}까지',
  'home.status.until.restart': '브로커가 다시 시작될 때까지',
  'home.status.unlockedTitle': '보관함 잠금 해제됨, {until}',
  'home.status.unlockedNote': '완료: 보관함이 {until} 잠금 해제된 상태입니다. 그 후에는 브로커가 보관함 비밀번호를 다시 요청합니다.',
  'home.status.agentsOnline': { other: '연결된 에이전트 {count}개' },
  'home.status.noAgents': '현재 연결된 에이전트가 없습니다',
  'home.status.lockNow': '지금 잠금',
  'home.status.shorten': '기간 단축',
  'home.status.weakened': '보호 수준 낮춤',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': '에이전트가 항목을 처음 사용할 때 브로커가 사용자에게 묻지 않습니다',
  'home.status.weakenedAnyHost': '비밀번호를 항목의 주소뿐 아니라 모든 주소로 보낼 수 있습니다',
  'home.status.weakenedFix': '설정에서 보호 켜기',

  // Status card: locked
  'home.status.restoring': '보관함 접근을 복구하는 중…',
  'home.status.needPassword': '보관함 비밀번호 필요',
  'home.status.lockedLead': '보관함이 잠겨 있습니다. 에이전트는 항목을 사용할 수 없으며 요청은 거부됩니다.',
  'home.status.restoringDetail': '브로커가 서버에서 저장된 로그인을 확인하고 있습니다. 몇 초 걸립니다.',
  'home.status.agentStopped': '에이전트가 중단되었습니다',
  'home.status.agentStoppedItem': '{agent}이(가) "{item}"의 비밀번호를 가져오지 못했습니다. 보관함이 잠겨 있습니다.',
  'home.status.agentStoppedNoItem': '{agent}이(가) 비밀번호를 가져오지 못했습니다. 보관함이 잠겨 있습니다.',
  'home.status.agentStoppedHint': '보관함 비밀번호를 입력한 다음 에이전트에게 다시 시도하도록 요청하세요.',

  // Dialog: shorten the retention period
  'home.term.title': '비밀번호 기억 기간 단축',
  'home.term.current': '비밀번호는 {until} 기억됩니다. 여기서는 기간을 줄이기만 할 수 있습니다. 늘리려면 보관함을 잠근 뒤 비밀번호를 다시 입력하세요. 새 기간은 그곳에서 선택합니다.',
  'home.term.label': '비밀번호를 최대 이 기간까지만 기억 (마지막으로 입력한 시점부터 계산)',
  'home.term.memoryOnly': '비밀번호는 브로커가 다시 시작될 때까지만 기억됩니다. 더 짧은 기간은 없습니다.',
  'home.term.lockAndRelogin': '잠그고 비밀번호 다시 입력',
  'home.term.cancel': '취소',
  'home.lockConfirm.title': '보관함을 잠글까요?',
  'home.lockConfirm.confirm': '잠금',
  'home.lockConfirm.text': '보관함 비밀번호를 다시 입력할 때까지 에이전트는 항목을 사용할 수 없습니다. 새 기간도 그때 선택할 수 있습니다.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': '이미 실행 중인 에이전트가 있다면 완전히 닫았다가 다시 여세요. 그러면 브로커를 인식합니다.',
  'home.agents.state.connected': '연결됨',
  'home.agents.state.notConnected': '발견됨, 연결되지 않음',
  'home.agents.state.repair': '연결 복구 필요',
  'home.agents.state.notInstalled': '찾을 수 없음',
  'home.agents.state.manual': '수동 작업 필요',
  'home.agents.state.unavailable': '사용할 수 없음',
  'home.agents.foundRestart': '발견됨, 에이전트를 다시 시작하세요',
  'home.agents.connect': '연결',
  'home.agents.repair': '연결 복구',
  'home.agents.disconnect': '연결 해제',
  'home.agents.hubNote': '상태는 이 컴퓨터의 Agent Hub 연결 목록에서 가져옵니다. 연결은 Agent Hub에서만 제거할 수 있습니다.',
  'home.agents.copyConfig': '구성 복사',
  'home.agents.copied': '복사됨',
  'home.agents.copyFailed': '복사하지 못했습니다. 텍스트를 선택해 직접 복사하세요.',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': '적합한 도구를 찾지 못했습니다',
  'home.wrap.expertIntro': '브로커가 감싸는 명령:',
} satisfies Dict;
