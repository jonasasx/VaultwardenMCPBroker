import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'Sem conexão com o broker neste computador. Ele pode ter parado. Feche a janela e abra “Vaultwarden MCP Broker” pelo menu Iniciar.',
  'errors.timeout': 'O broker não respondeu a tempo. Tente novamente.',
  'errors.unauthorized': 'Feche a janela e abra “Vaultwarden MCP Broker” pelo menu Iniciar.',
  'errors.badToken':
    'O link de acesso expirou: ele funciona por meio minuto e apenas uma vez. Feche a janela e abra “Vaultwarden MCP Broker” pelo menu Iniciar.',
  'errors.generic': 'Não deu certo. Tente novamente e, se o erro continuar, copie abaixo os detalhes para o suporte.',
  'errors.form.serverRequired': 'Digite o endereço do cofre',
  'errors.form.serverInvalid': 'O endereço do servidor não é válido',
  'errors.form.serverHttps': 'O endereço do servidor deve começar com https://',
  'errors.form.emailRequired': 'Digite o seu e-mail',
  'errors.form.emailInvalid': 'O endereço de e-mail não é válido',
} satisfies Dict;
