import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'Inicio',
  'home.pending.title': 'Esperan tu decisión',
  'home.pending.emptyTitle': 'Nada espera respuesta',
  'home.pending.emptyText': 'Cuando un agente necesite un elemento de la caja fuerte, la solicitud aparecerá aquí y la ventana se abrirá sola.',
  'home.recent.title': 'Actividad reciente',
  'home.recent.viewAll': 'Registro completo',
  'home.recent.emptyTitle': 'Todavía no ha pasado nada',
  'home.recent.emptyText': 'Aquí aparecerán las solicitudes de los agentes y tus respuestas.',

  // Status card: unlocked
  'home.status.until.date': 'hasta el {date}',
  'home.status.until.restart': 'hasta que se reinicie el broker',
  'home.status.unlockedTitle': 'Caja fuerte desbloqueada {until}',
  'home.status.unlockedNote': 'Listo: la caja fuerte está desbloqueada {until}. Después, el broker volverá a pedir la contraseña de la caja fuerte.',
  'home.status.agentsOnline': { one: '{count} agente conectado', many: '{count} agentes conectados', other: '{count} agentes conectados' },
  'home.status.noAgents': 'ningún agente conectado ahora mismo',
  'home.status.lockNow': 'Bloquear ahora',
  'home.status.shorten': 'Acortar el plazo',
  'home.status.weakened': 'Protección reducida',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': 'el broker no te pregunta cuando un agente usa un elemento por primera vez',
  'home.status.weakenedAnyHost': 'una contraseña se puede enviar a cualquier dirección, no solo a la dirección del elemento',
  'home.status.weakenedFix': 'Activa la protección en los ajustes',

  // Status card: locked
  'home.status.restoring': 'Restableciendo el acceso a la caja fuerte…',
  'home.status.needPassword': 'Hace falta la contraseña de la caja fuerte',
  'home.status.lockedLead': 'La caja fuerte está bloqueada: los agentes no pueden usar elementos y sus solicitudes se rechazan.',
  'home.status.restoringDetail': 'El broker está comprobando con el servidor el inicio de sesión guardado. Esto tarda unos segundos.',
  'home.status.agentStopped': 'Un agente se detuvo',
  'home.status.agentStoppedItem': '{agent} no pudo obtener la contraseña de «{item}»: la caja fuerte está bloqueada.',
  'home.status.agentStoppedNoItem': '{agent} no pudo obtener la contraseña: la caja fuerte está bloqueada.',
  'home.status.agentStoppedHint': 'Introduce la contraseña de la caja fuerte y luego pide al agente que lo intente de nuevo.',

  // Dialog: shorten the retention period
  'home.term.title': 'Acortar cuánto tiempo se recuerda la contraseña',
  'home.term.current': 'La contraseña se recuerda {until}. Aquí solo puedes acortar el plazo. Para ampliarlo, bloquea la caja fuerte e introduce la contraseña de nuevo: allí se elige el nuevo plazo.',
  'home.term.label': 'Recordar la contraseña como máximo durante (se cuenta desde la última vez que la introdujiste)',
  'home.term.memoryOnly': 'La contraseña se recuerda solo hasta que se reinicie el broker. No hay un plazo más corto.',
  'home.term.lockAndRelogin': 'Bloquear e introducir la contraseña de nuevo',
  'home.term.cancel': 'Cancelar',
  'home.lockConfirm.title': '¿Bloquear la caja fuerte?',
  'home.lockConfirm.confirm': 'Bloquear',
  'home.lockConfirm.text': 'Los agentes no podrán usar elementos hasta que introduzcas de nuevo la contraseña de la caja fuerte. Allí también podrás elegir un nuevo plazo.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'Si un agente ya estaba en ejecución, reinícialo: ciérralo y ábrelo de nuevo, y así verá el broker.',
  'home.agents.state.connected': 'Conectado',
  'home.agents.state.notConnected': 'Encontrado, no conectado',
  'home.agents.state.repair': 'La conexión necesita reparación',
  'home.agents.state.notInstalled': 'No encontrado',
  'home.agents.state.manual': 'Hace falta un paso manual',
  'home.agents.state.unavailable': 'No disponible',
  'home.agents.foundRestart': 'Encontrado, reinicia el agente',
  'home.agents.connect': 'Conectar',
  'home.agents.repair': 'Reparar la conexión',
  'home.agents.disconnect': 'Desconectar',
  'home.agents.hubNote': 'El estado procede de la lista de conexiones de Agent Hub en este equipo. La conexión solo se puede eliminar en el propio Agent Hub.',
  'home.agents.copyConfig': 'Copiar configuración',
  'home.agents.copied': 'Copiado',
  'home.agents.copyFailed': 'No se pudo copiar. Selecciona el texto y cópialo a mano.',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'No se encontraron herramientas adecuadas',
  'home.wrap.expertIntro': 'Comandos que envuelve el broker:',
} satisfies Dict;
