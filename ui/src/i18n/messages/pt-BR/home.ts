import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'Início',
  'home.pending.title': 'Aguardando a sua decisão',
  'home.pending.emptyTitle': 'Nada aguardando resposta',
  'home.pending.emptyText': 'Quando um agente precisar de um item do cofre, a solicitação aparecerá aqui e a janela abrirá sozinha.',
  'home.recent.title': 'Atividade recente',
  'home.recent.viewAll': 'Registro completo',
  'home.recent.emptyTitle': 'Nada aconteceu ainda',
  'home.recent.emptyText': 'As solicitações de itens feitas pelos agentes e as suas respostas aparecerão aqui.',

  // Status card: unlocked
  'home.status.until.date': 'até {date}',
  'home.status.until.restart': 'até o broker reiniciar',
  'home.status.unlockedTitle': 'Cofre desbloqueado {until}',
  'home.status.unlockedNote': 'Pronto: o cofre está desbloqueado {until}. Depois disso, o broker pedirá a senha do cofre novamente.',
  'home.status.agentsOnline': { one: '{count} agente conectado', many: '{count} agentes conectados', other: '{count} agentes conectados' },
  'home.status.noAgents': 'nenhum agente conectado no momento',
  'home.status.lockNow': 'Bloquear agora',
  'home.status.shorten': 'Reduzir o prazo',
  'home.status.weakened': 'Proteção reduzida',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': 'o broker não pergunta a você quando um agente usa um item pela primeira vez',
  'home.status.weakenedAnyHost': 'uma senha pode ser enviada para qualquer endereço, não apenas para o endereço do item',
  'home.status.weakenedFix': 'Ativar a proteção nas configurações',

  // Status card: locked
  'home.status.restoring': 'Restaurando o acesso ao cofre…',
  'home.status.needPassword': 'É necessária a senha do cofre',
  'home.status.lockedLead': 'O cofre está bloqueado: os agentes não podem usar itens e as solicitações deles são recusadas.',
  'home.status.restoringDetail': 'O broker está verificando o login salvo com o servidor. Isso leva alguns segundos.',
  'home.status.agentStopped': 'Um agente parou',
  'home.status.agentStoppedItem': '{agent} não conseguiu obter a senha de “{item}”: o cofre está bloqueado.',
  'home.status.agentStoppedNoItem': '{agent} não conseguiu obter a senha: o cofre está bloqueado.',
  'home.status.agentStoppedHint': 'Digite a senha do cofre e peça ao agente que tente novamente.',

  // Dialog: shorten the retention period
  'home.term.title': 'Reduzir por quanto tempo a senha é lembrada',
  'home.term.current': 'A senha é lembrada {until}. Aqui você só pode reduzir o prazo. Para estendê-lo, bloqueie o cofre e digite a senha novamente: o novo prazo é escolhido lá.',
  'home.term.label': 'Lembrar a senha por no máximo (contado a partir da última vez que você a digitou)',
  'home.term.memoryOnly': 'A senha é lembrada apenas até o broker reiniciar. Não há um prazo menor.',
  'home.term.lockAndRelogin': 'Bloquear e digitar a senha novamente',
  'home.term.cancel': 'Cancelar',
  'home.lockConfirm.title': 'Bloquear o cofre?',
  'home.lockConfirm.confirm': 'Bloquear',
  'home.lockConfirm.text': 'Os agentes não poderão usar itens até que você digite a senha do cofre novamente. Lá você também pode escolher um novo prazo.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'Se um agente já estava em execução, reinicie-o: feche e abra novamente, para que ele veja o broker.',
  'home.agents.state.connected': 'Conectado',
  'home.agents.state.notConnected': 'Encontrado, não conectado',
  'home.agents.state.repair': 'A conexão precisa de reparo',
  'home.agents.state.notInstalled': 'Não encontrado',
  'home.agents.state.manual': 'É necessária uma etapa manual',
  'home.agents.state.unavailable': 'Indisponível',
  'home.agents.foundRestart': 'Encontrado, reinicie o agente',
  'home.agents.connect': 'Conectar',
  'home.agents.repair': 'Reparar conexão',
  'home.agents.disconnect': 'Desconectar',
  'home.agents.hubNote': 'O estado vem da lista de conexões do Agent Hub neste computador. A conexão só pode ser removida no próprio Agent Hub.',
  'home.agents.copyConfig': 'Copiar configuração',
  'home.agents.copied': 'Copiado',
  'home.agents.copyFailed': 'Não foi possível copiar. Selecione o texto e copie manualmente.',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'Nenhuma ferramenta adequada encontrada',
  'home.wrap.expertIntro': 'Comandos que o broker encapsula:',
} satisfies Dict;
