import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'Como atualizar',
  'updates.policy.auto': 'Instalar automaticamente',
  'updates.policy.notify': 'Apenas avisar',
  'updates.policy.off': 'Não verificar',
  'updates.policy.autoHelp': 'O broker verifica se há atualizações, baixa a versão assinada e a instala quando nenhuma solicitação de agente está aguardando resposta.',
  'updates.policy.notifyHelp': 'O broker verifica se há atualizações e avisa você. Você mesmo instala a versão com o botão “Atualizar agora”. As atualizações obrigatórias são instaladas automaticamente.',
  'updates.policy.offHelp': 'O broker não procura atualizações. Você pode verificar manualmente com o botão “Verificar agora”.',

  // State line
  'updates.status.unchecked': 'Nenhuma verificação foi feita ainda.',
  'updates.status.upToDate': 'Você tem a versão mais recente.',
  'updates.status.upToDateChecked': 'Você tem a versão mais recente. Verificado em {date}.',
  'updates.status.available': 'A versão {version} está disponível.',
  'updates.status.availableChecked': 'A versão {version} está disponível. Verificado em {date}.',
  'updates.status.availableForced': 'A versão {version} está disponível. Ela é obrigatória: a sua versão não é mais compatível.',
  'updates.status.applying': 'Atualizando para a versão {version}. O broker será reiniciado e a janela perderá a conexão por alguns segundos.',
  'updates.status.error': 'Não foi possível verificar se há atualizações.',
  'updates.status.errorChecked': 'Não foi possível verificar se há atualizações. Última tentativa em {date}.',

  // Result of the last update
  'updates.result.applied': '{date}: atualizado da versão {from} para a {to}.',
  'updates.result.rolledBack': '{date}: a atualização para a versão {to} falhou e a versão {from} foi restaurada.',
  'updates.result.failed': '{date}: a atualização para a versão {to} falhou.',

  // Settings section
  'updates.currentVersion': 'Versão instalada',
  'updates.checkNow': 'Verificar agora',
  'updates.updateNow': 'Atualizar agora',
  'updates.waitApprovals': 'O botão fica disponível depois que você responder às solicitações dos agentes.',
  'updates.consent.title': 'O cofre será bloqueado',
  'updates.consent.confirm': 'Atualizar e bloquear',
  'updates.consent.text': 'Neste momento, a senha é mantida apenas na memória do broker. Depois da atualização, o broker reinicia e a esquece: os agentes não poderão usar itens até que você digite a senha do cofre novamente.',

  // Banner on the home page
  'updates.banner.released': 'A versão {version} foi lançada.',
  'updates.banner.forced': 'Ela é obrigatória: a sua versão não é mais compatível.',
  'updates.banner.install': 'Você pode instalá-la nas configurações.',
  'updates.banner.open': 'Abrir configurações',
} satisfies Dict;
