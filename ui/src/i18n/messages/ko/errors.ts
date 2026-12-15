import type { Dict } from '../../index';

export default {
  'errors.noConnection': '이 컴퓨터의 브로커와 연결할 수 없습니다. 브로커가 중지되었을 수 있습니다. 창을 닫고 시작 메뉴에서 "Vaultwarden MCP Broker"를 여세요.',
  'errors.timeout': '브로커가 제때 응답하지 않았습니다. 다시 시도하세요.',
  'errors.unauthorized': '창을 닫고 시작 메뉴에서 "Vaultwarden MCP Broker"를 여세요.',
  'errors.badToken':
    '로그인 링크가 만료되었습니다. 링크는 30초 동안, 한 번만 사용할 수 있습니다. 창을 닫고 시작 메뉴에서 "Vaultwarden MCP Broker"를 여세요.',
  'errors.generic': '작업을 완료하지 못했습니다. 다시 시도하고, 오류가 계속되면 아래에서 지원용 세부 정보를 복사하세요.',
  'errors.form.serverRequired': '보관함 주소를 입력하세요',
  'errors.form.serverInvalid': '서버 주소가 올바르지 않습니다',
  'errors.form.serverHttps': '서버 주소는 https://로 시작해야 합니다',
  'errors.form.emailRequired': '이메일을 입력하세요',
  'errors.form.emailInvalid': '이메일 주소가 올바르지 않습니다',
} satisfies Dict;
