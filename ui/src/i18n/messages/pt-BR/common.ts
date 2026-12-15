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
  'common.risk.keep': 'Manter ativado',
  'common.risk.updateAuto.title': 'Instalar as atualizações automaticamente?',
  'common.risk.updateAuto.text':
    'As versões novas serão instaladas sem perguntar a você. Quem assina as versões passa a decidir o que roda ao lado do seu cofre. Sem isso, o broker apenas avisa que há uma versão nova.',
  'common.risk.verifySystem':
    'Depois que você confirmar aqui, o sistema perguntará mais uma vez na tela deste computador (PIN, impressão digital ou senha).',
  'common.risk.verifyChallenge':
    'Depois que você confirmar aqui, uma caixa de diálogo com um código será aberta na tela deste computador. Você digita o código aqui.',
  'common.risk.verifyUnavailable': 'Este computador não consegue perguntar a você na tela dele, então o broker recusará esta alteração.',
  'common.verify.waitingTitle': 'Confirme neste computador',
  'common.verify.waitingText':
    'O sistema está pedindo que você confirme. Olhe a tela deste computador: ele pode pedir o PIN, a impressão digital ou a senha.',
  'common.verify.codeTitle': 'Digite o código da caixa de diálogo',
  'common.verify.codeText':
    'Há uma caixa de diálogo com um código aberta na tela deste computador. Digite o código aqui para confirmar. Se não foi você quem iniciou isso, feche a caixa e não faça nada.',
  'common.verify.codeLabel': 'Código da caixa de diálogo',
  'common.verify.triesLeft': 'Tentativas restantes: {count}.',
  'common.verify.submit': 'Confirmar',
  'common.verify.cancelled': 'Não confirmado. Nada foi alterado.',
  'common.risk.updateAuto.confirm': 'Instalar automaticamente',
  'common.risk.updateAuto.keep': 'Apenas avisar',
  'common.risk.userVerification.title': 'Desativar a confirmação pelo sistema?',
  'common.risk.userVerification.text':
    'Agora o sistema operacional pergunta a você na tela antes de o login salvo sair do broker, antes de reduzir uma proteção e antes de liberar um agente. Se você desativar, essas etapas passam sem pergunta, e um processo executado como você também pode alterar a proteção. Desative somente em um computador em que você confia em tudo o que roda na sua conta.',
  'common.risk.userVerification.confirm': 'Desativar mesmo assim',
} satisfies Dict;
