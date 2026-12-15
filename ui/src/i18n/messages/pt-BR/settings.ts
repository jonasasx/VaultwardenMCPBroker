import type { Dict } from '../../index';

export default {
  'settings.title': 'Configurações',
  'settings.byAgentNotice': 'Esta janela foi aberta por um processo de agente, então a proteção não pode ser alterada aqui. Feche-a e abra “Vaultwarden MCP Broker” pelo menu Iniciar.',

  'settings.vault.title': 'Cofre',
  'settings.vault.description': 'De onde o broker obtém senhas e tokens para os agentes.',
  'settings.vault.serverLabel': 'Endereço do cofre',
  'settings.vault.serverHint': 'Por exemplo, https://vault.example.com',
  'settings.vault.serverHelpLabel': 'Onde encontro o endereço do cofre?',
  'settings.vault.serverHelp': 'Seu administrador informou o endereço, ou ele está no convite para o cofre. Se você não o tem, pergunte ao seu administrador.',
  'settings.vault.emailLabel': 'E-mail da conta',
  'settings.vault.lockFirst':
    'Para alterar o endereço ou o e-mail, bloqueie o cofre primeiro. O broker esquece a senha, então os agentes não podem usar itens até que você a digite novamente.',
  'settings.vault.lockNow': 'Bloquear agora',
  'settings.vault.save': 'Salvar',
  'settings.vault.saved': 'Cofre salvo. Para usá-lo, desbloqueie-o na página inicial.',
  'settings.vault.locked': 'O cofre está bloqueado. Para continuar, digite a senha do cofre na página inicial.',
  'settings.vault.changeTitle': 'A sua senha será enviada para outro endereço',
  'settings.vault.changeConfirm': 'Alterar endereço',
  'settings.vault.changeBody':
    'Você está alterando o endereço do cofre: a senha do cofre será enviada para “{newServer}” em vez de “{oldServer}”. Continue apenas se o seu administrador forneceu este endereço.',

  'settings.protection.title': 'Senha e proteção',
  'settings.protection.description': 'Por quanto tempo o broker não pede a sua senha e quando os agentes precisam da sua permissão.',
  'settings.protection.retentionLabel': 'Tempo padrão de retenção da senha',
  'settings.protection.askLabel': 'Perguntar no primeiro uso de um item',
  'settings.protection.askHint':
    'O broker pergunta a você antes que um agente use um item pela primeira vez. Para um site cujo endereço coincide com o do item, ele não pergunta: a senha vai apenas para esse endereço.',
  'settings.protection.bindLabel': 'Vincular ao endereço do item',
  'settings.protection.bindHint': 'A senha é enviada pela rede apenas ao site indicado no item.',
  'settings.protection.idleLabel': 'Bloquear por inatividade',
  'settings.protection.idleHint': 'O cofre é bloqueado se os agentes não usarem nenhum item durante o tempo escolhido.',
  'settings.protection.policyInvalid': 'O arquivo de restrições do administrador está danificado. Por enquanto, só está disponível “Até eu reiniciar o computador”.',
  'settings.unattended.title': 'Modo sem supervisão',
  'settings.unattended.description':
    'Para um computador em que os agentes trabalham sem ninguém diante da tela: os agentes recebem senhas e tokens sem perguntar a você.',
  'settings.unattended.stateOff': 'As perguntas estão ativadas: você responde a cada solicitação.',
  'settings.unattended.stateOn': 'O modo sem supervisão está ativado: os agentes recebem segredos sem perguntar a você.',
  'settings.unattended.endsAt': 'Termina {time}; depois as perguntas voltam sozinhas.',
  'settings.unattended.endsNever': 'Continua ativado até você desativá-lo.',
  'settings.unattended.risk':
    'Qualquer agente, e qualquer coisa que um agente leia (uma página da web, um arquivo, uma mensagem: injeção de prompt), pode extrair todos os segredos do cofre. Você só verá isso depois, no registro de atividades. O que continua valendo: o cofre precisa estar desbloqueado, o item precisa existir, um item que tem endereços só é enviado a esses endereços, e as senhas continuam ocultas na saída que o agente vê.',
  'settings.unattended.durationLabel': 'Por quanto tempo',
  'settings.unattended.duration.1h': '1 hora',
  'settings.unattended.duration.24h': '24 horas',
  'settings.unattended.duration.7d': '7 dias',
  'settings.unattended.duration.forever': 'Até eu desativar',
  'settings.unattended.turnOn': 'Ativar o modo sem supervisão…',
  'settings.unattended.turnOff': 'Reativar as perguntas',
  'settings.unattended.turnedOff': 'As perguntas estão ativadas de novo.',
  'settings.unattended.turnedOn': 'O modo sem supervisão está ativado.',

  'settings.signal.title': 'Sinal para novas solicitações',
  'settings.signal.description':
    'Se a janela estiver fechada, o broker mostra por conta própria uma notificação do Windows “Um agente está aguardando a sua resposta”. Aqui você define o sinal para quando a aba da janela estiver aberta.',
  'settings.signal.soundLabel': 'Som em uma nova solicitação',
  'settings.signal.soundHint': 'Dois bipes curtos.',
  'settings.signal.notifyLabel': 'Notificação do navegador',
  'settings.signal.notifyHintDenied': 'O navegador bloqueou as notificações desta página. Permita-as nas configurações do site.',
  'settings.signal.notifyHint': 'Exibida quando a aba não está visível. O navegador pedirá permissão.',
  'settings.signal.unsupported': 'Este navegador não consegue exibir notificações.',
  'settings.signal.denied': 'O navegador não permitiu notificações. Permita-as para esta página nas configurações do site na barra de endereço e ative esta opção novamente.',

  'settings.agents.title': 'Agentes',
  'settings.agents.description': 'Quais agentes neste computador estão conectados ao broker.',
  'settings.wrap.title': 'Proteger a digitação de senhas no navegador do agente',
  'settings.wrap.description':
    'Se um agente controla um navegador, o broker pode preencher as senhas nas páginas por conta própria, sem mostrá-las ao agente. O agente aplica a alteração depois de reiniciar.',
  'settings.updates.title': 'Atualizações',
  'settings.updates.description':
    'As versões novas do broker são assinadas pelo desenvolvedor, e o broker não instala um arquivo sem assinatura. Por padrão, ele apenas avisa que há uma versão nova; você mesmo a instala.',
  'settings.updates.policySaved': 'Método de atualização salvo.',

  'settings.about.title': 'Sobre',
  'settings.about.version': 'Versão',
  'settings.about.connected': 'Agentes conectados',
  'settings.about.found': 'Encontrados neste computador',
  'settings.about.foundNone': 'nenhum encontrado',
  'settings.about.limit': 'Limite do administrador',
  'settings.about.limitDays': {
    one: 'a senha pode ser lembrada por no máximo {count} dia',
    many: 'a senha pode ser lembrada por no máximo {count} dias',
    other: 'a senha pode ser lembrada por no máximo {count} dias',
  },
  'settings.about.limitSession': 'a senha é lembrada apenas até o broker reiniciar',
  'settings.expert.address': 'Endereço da janela: {address}. A janela só está disponível a partir deste computador, e a sessão dela existe na memória da aba.',
  'settings.expert.commands':
    'Abra a janela pela linha de comando: {open}. Status: {status}. Bloqueio: {lock}.',
  'settings.expert.keyStore':
    'O broker guarda não a senha, mas uma chave de acesso criptografada no repositório de chaves protegido do sistema. O tempo de vida dela é definido acima.',

  'settings.language.title': 'Idioma',
  'settings.language.description': 'O idioma desta janela. A escolha é salva no broker, então as outras janelas também a usam.',
  'settings.language.group': 'Idioma da interface',
  'settings.language.system': 'Padrão do sistema',
  'settings.language.systemNow': 'agora {language}',
  'settings.verifyUnavailable':
    'A confirmação pelo sistema está ativada, mas este computador não consegue perguntar a você na tela dele, então as alterações que reduzem a proteção e as respostas que liberam um agente são recusadas aqui.',
  'settings.verification.title':
    'Confirmação pelo sistema operacional',
  'settings.verification.description':
    'Modo estrito opcional. Quando ativado, o sistema operacional pergunta a você na tela deste computador antes de o login salvo sair do broker, antes de reduzir uma proteção e antes de liberar um agente.',
  'settings.verification.label':
    'Perguntar a mim na tela',
  'settings.verification.hint':
    'Desativado por padrão: o broker confia em quem está conectado a este computador. O sistema pergunta com PIN, impressão digital ou a senha da conta.',
  'settings.verification.limits':
    'É um reforço opcional. Processos do mesmo usuário neste computador podem ler o login salvo de qualquer forma, e enquanto este modo está desativado, um agente executado como você também pode alterar estas configurações. Em computadores gerenciados, usuários separados ou contêineres protegem melhor.',
  'settings.verification.pinned':
    'O administrador exige esta confirmação, então ela não pode ser desativada aqui.',
  'settings.verification.turnedOn':
    'A confirmação pelo sistema está ativada.',
  'settings.verification.turnedOff':
    'A confirmação pelo sistema está desativada.',
} satisfies Dict;
