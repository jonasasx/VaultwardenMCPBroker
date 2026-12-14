import type { Dict } from '../../index';

export default {
  'unlock.submit': '잠금 해제',
  'unlock.checking': '주소를 확인하는 중…',
  'unlock.wait': '{seconds}초 기다리세요',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': '보관함 비밀번호를 입력하세요',
  'unlock.validate.codeEmpty': '인증 코드를 입력하세요',
  'unlock.validate.codeDigits': '코드는 숫자로만 이루어져 있습니다',
  'unlock.codeLimit': '코드를 세 번 잘못 입력했습니다. 보관함 비밀번호를 다시 입력하면 브로커가 새 코드를 요청합니다.',

  // Second step: verification code
  'unlock.twofactor.title': '인증 코드',
  'unlock.twofactor.why': '보관함이 본인이 맞는지 한 번 더 확인하도록 요구합니다. 이는 브로커가 아니라 사용자 계정을 보호하기 위한 것입니다. 비밀번호를 다시 입력할 필요는 없습니다.',
  'unlock.twofactor.authenticatorHelp': '휴대폰의 인증 앱을 열고 이 보관함의 6자리 코드를 입력하세요.',
  'unlock.twofactor.emailHelp': '보관함이 이메일로 코드를 보냅니다. "이메일로 코드 보내기"를 누른 다음 아래에 코드를 입력하세요.',
  'unlock.twofactor.methodLabel': '인증 방법',
  'unlock.twofactor.methodApp': '인증 앱',
  'unlock.twofactor.methodEmail': '이메일로 받은 코드',
  'unlock.twofactor.sendEmail': '이메일로 코드 보내기',
  'unlock.twofactor.resendEmail': '코드 다시 보내기',
  'unlock.twofactor.emailSent': '코드를 보냈습니다. 이메일을 확인하세요.',
  'unlock.twofactor.attempt': '{max}번 중 {attempt}번째 시도입니다.',
  'unlock.twofactor.codeLabel': '코드',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': '비밀번호로 돌아가기',
  'unlock.twofactor.confirm': '확인',

  // Errors with a next step
  'unlock.unsupported.hint': '해결 방법: 브라우저에서 보관함에 로그인하고 계정 설정을 연 다음 인증 앱 코드 또는 이메일 코드를 켜고 여기로 돌아오세요.',
  'unlock.newDevice.hint': '해결 방법: 보관함에서 온 이메일을 열어 새 기기를 승인한 다음 "{submit}"을(를) 다시 누르세요.',

  // Connect mode (setup wizard)
  'unlock.server.label': '보관함 주소',
  'unlock.server.hintSuggested': '관리자가 제안한 주소입니다. 다른 주소를 받았다면 바꿔 입력하세요.',
  'unlock.server.hintExample': '예: https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': '어디서 찾을 수 있나요?',
  'unlock.server.help': '관리자가 비밀번호 보관함의 주소를 알려 주었거나 초대장에 적혀 있습니다. 보통 https://vault.example.com 같은 형태입니다. 주소가 없다면 관리자에게 문의하세요.',
  'unlock.server.invalid': '주소가 올바르지 않습니다',
  'unlock.server.checkFailed': '주소를 확인하지 못했습니다',
  'unlock.server.continueAnyway': '그래도 계속',
  'unlock.email.label': '계정 이메일',
  'unlock.email.hint': '보관함에 로그인할 때 사용하는 이메일입니다.',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': '보관함 비밀번호',
  'unlock.password.forgotLabel': '비밀번호를 잊으셨나요?',
  'unlock.password.forgot': '브로커는 비밀번호를 알지 못하며 복구할 수도 없습니다. 보관함 관리자에게 문의하세요. 접근 권한을 재설정하는 데 도움을 받을 수 있습니다.',
  'unlock.password.safeLabel': '여기에 비밀번호를 입력해도 안전한 이유는 무엇인가요?',
  'unlock.password.safe': '이 페이지는 브로커가 사용자의 컴퓨터에서 직접 열며 네트워크에서는 접근할 수 없습니다. 비밀번호는 사용자의 보관함 서버로만 전송되고 창이나 기록을 포함해 어디에도 저장되지 않습니다.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': '비밀번호가 다른 주소로 전송됩니다',
  'unlock.confirmServer.confirm': '새 주소로 비밀번호 보내기',
  'unlock.confirmServer.cancel': '취소',
  'unlock.confirmServer.text': '보관함 주소를 변경하고 있습니다. 보관함 비밀번호가 "{saved}" 대신 "{url}"(으)로 전송됩니다. 관리자에게서 이 주소를 받은 경우에만 계속하세요.',
} satisfies Dict;
