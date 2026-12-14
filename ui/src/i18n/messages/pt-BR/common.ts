import type { Dict } from '../../index';

export default {
  'common.close': 'Fechar',
  'common.cancel': 'Cancelar',
  'common.retry': 'Tentar novamente',
  'common.loading': 'Carregando…',
  'common.expertTitle': 'Para usuários avançados',
  'common.password.show': 'Mostrar senha',
  'common.password.hide': 'Ocultar senha',
  'common.support.copy': 'Copiar detalhes para o suporte',
  'common.support.copied': 'Detalhes copiados',
  'common.support.copyFailed': 'Não foi possível copiar. Informe ao seu administrador: “{code}”.',
  'common.risk.askOnFirstUse.title': 'Desativar a pergunta no primeiro uso de um item?',
  'common.risk.askOnFirstUse.text':
    'Agora, um agente não pode usar um item até que você permita. Se você desativar a pergunta, qualquer agente neste computador poderá usar qualquer item do cofre sem o seu conhecimento. Desative apenas se você confiar em todos os agentes executados aqui.',
  'common.risk.askOnFirstUse.confirm': 'Desativar mesmo assim',
  'common.risk.bindHost.title': 'Desativar a vinculação ao endereço do item?',
  'common.risk.bindHost.text':
    'Agora, o broker entrega a senha a uma requisição de rede apenas para o site indicado no item. Se você desativar a vinculação, um agente poderá enviar a senha do item para qualquer endereço, inclusive um que não seja seu. Desative apenas se você entender por que precisa disso.',
  'common.risk.bindHost.confirm': 'Desativar mesmo assim',
  'common.risk.unattended.title': 'Ativar o modo sem supervisão?',
  'common.risk.unattended.text':
    'Os agentes receberão qualquer senha, token ou chave do cofre sem perguntar a você, e as solicitações deixarão de aparecer. Um agente, ou qualquer pessoa que consiga colocar um texto na frente de um agente (uma página da web, um arquivo, uma mensagem: injeção de prompt), pode extrair todos os segredos do cofre. Você só verá isso depois, no registro de atividades. A verificação do endereço dos itens que têm endereço continua ativa. Ative apenas em um computador em que ninguém esteja diante da tela para responder.',
  'common.risk.unattended.confirm': 'Ativar o modo sem supervisão',
  'common.risk.unattended.keep': 'Continuar perguntando',
  'common.risk.explain': 'Para confirmar que é você, digite o código mostrado abaixo. O código é válido por 2 minutos.',
  'common.risk.stale': 'O código anterior expirou ou foi digitado incorretamente. Um novo código é exibido.',
  'common.risk.codeLabel': 'Código de confirmação',
  'common.risk.enterCode': 'Digite o código',
  'common.risk.keep': 'Manter ativado',
} satisfies Dict;
