import type { Dict } from '../../index';

export default {
  'unlock.submit': 'Desbloquear',
  'unlock.checking': 'Verificando o endereço…',
  'unlock.wait': 'Aguarde {seconds} s',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'Digite a senha do cofre',
  'unlock.validate.codeEmpty': 'Digite o código de verificação',
  'unlock.validate.codeDigits': 'O código contém apenas dígitos',
  'unlock.codeLimit': 'O código estava errado três vezes. Digite a senha do cofre novamente e o broker solicitará um novo código.',

  // Second step: verification code
  'unlock.twofactor.title': 'Código de verificação',
  'unlock.twofactor.why': 'O cofre pede que você confirme pela segunda vez que é você. Isso protege a sua conta, não o broker. Você não precisa digitar a senha novamente.',
  'unlock.twofactor.authenticatorHelp': 'Abra o aplicativo autenticador no seu celular e digite o código de seis dígitos deste cofre.',
  'unlock.twofactor.emailHelp': 'O cofre enviará um código para o seu e-mail. Clique em “Enviar código por e-mail” e digite-o abaixo.',
  'unlock.twofactor.methodLabel': 'Método de verificação',
  'unlock.twofactor.methodApp': 'Aplicativo autenticador',
  'unlock.twofactor.methodEmail': 'Código por e-mail',
  'unlock.twofactor.sendEmail': 'Enviar código por e-mail',
  'unlock.twofactor.resendEmail': 'Enviar o código novamente',
  'unlock.twofactor.emailSent': 'Código enviado. Verifique o seu e-mail.',
  'unlock.twofactor.attempt': 'Tentativa {attempt} de {max}.',
  'unlock.twofactor.codeLabel': 'Código',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'Voltar à senha',
  'unlock.twofactor.confirm': 'Confirmar',

  // Errors with a next step
  'unlock.unsupported.hint': 'O que fazer: entre no cofre em um navegador, abra as configurações da conta, ative um código de um aplicativo autenticador ou um código por e-mail e volte aqui.',
  'unlock.newDevice.hint': 'O que fazer: abra o e-mail enviado pelo cofre, confirme o novo dispositivo e clique em “{submit}” novamente.',

  // Connect mode (setup wizard)
  'unlock.server.label': 'Endereço do cofre',
  'unlock.server.hintSuggested': 'O endereço foi sugerido pelo seu administrador. Se você recebeu outro, substitua-o.',
  'unlock.server.hintExample': 'Por exemplo, https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'Onde encontro isso?',
  'unlock.server.help': 'Seu administrador informou o endereço do cofre de senhas, ou ele está no convite. Costuma ser parecido com https://vault.example.com. Se você não tem o endereço, pergunte ao seu administrador.',
  'unlock.server.invalid': 'O endereço não é válido',
  'unlock.server.checkFailed': 'Não foi possível verificar o endereço',
  'unlock.server.continueAnyway': 'Continuar mesmo assim',
  'unlock.email.label': 'E-mail da conta',
  'unlock.email.hint': 'O que você usa para entrar no cofre.',
  'unlock.email.placeholder': 'nome@example.com',

  // Password step
  'unlock.password.label': 'Senha do cofre',
  'unlock.password.forgotLabel': 'Esqueceu a senha?',
  'unlock.password.forgot': 'O broker não conhece a senha e não pode recuperá-la. Pergunte ao administrador do cofre: ele pode ajudar a redefinir o acesso.',
  'unlock.password.safeLabel': 'Por que é seguro digitar a senha aqui?',
  'unlock.password.safe': 'Esta página é aberta pelo próprio broker no seu computador e não pode ser acessada pela rede. A senha vai apenas para o servidor do seu cofre e não é guardada em lugar nenhum: nem na janela, nem no registro.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'A senha será enviada para outro endereço',
  'unlock.confirmServer.confirm': 'Enviar a senha para o novo endereço',
  'unlock.confirmServer.cancel': 'Cancelar',
  'unlock.confirmServer.text': 'Você está alterando o endereço do cofre: a senha do cofre irá para “{url}” em vez de “{saved}”. Continue apenas se o seu administrador forneceu este endereço.',
} satisfies Dict;
