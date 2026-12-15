import type { Dict } from '../../index';

export default {
  'settings.title': 'Ajustes',
  'settings.byAgentNotice': 'Esta ventana la abrió el proceso de un agente, así que aquí no se puede cambiar la protección. Ciérrala y abre «Vaultwarden MCP Broker» desde el menú Inicio.',

  'settings.vault.title': 'Caja fuerte',
  'settings.vault.description': 'De dónde obtiene el broker las contraseñas y los tokens para los agentes.',
  'settings.vault.serverLabel': 'Dirección de la caja fuerte',
  'settings.vault.serverHint': 'Por ejemplo, https://vault.example.com',
  'settings.vault.serverHelpLabel': '¿Dónde encuentro la dirección de la caja fuerte?',
  'settings.vault.serverHelp': 'Tu administrador te dio la dirección, o está en la invitación a la caja fuerte. Si no la tienes, pídesela a tu administrador.',
  'settings.vault.emailLabel': 'Correo de la cuenta',
  'settings.vault.lockFirst':
    'Para cambiar la dirección o el correo, bloquea primero la caja fuerte. El broker olvida la contraseña, así que los agentes no podrán usar elementos hasta que la introduzcas de nuevo.',
  'settings.vault.lockNow': 'Bloquear ahora',
  'settings.vault.save': 'Guardar',
  'settings.vault.saved': 'Caja fuerte guardada. Para usarla, desbloquéala en la página de inicio.',
  'settings.vault.locked': 'La caja fuerte está bloqueada. Para continuar, introduce la contraseña de la caja fuerte en la página de inicio.',
  'settings.vault.changeTitle': 'Tu contraseña se enviará a otra dirección',
  'settings.vault.changeConfirm': 'Cambiar la dirección',
  'settings.vault.changeBody':
    'Vas a cambiar la dirección de la caja fuerte: tu contraseña de la caja fuerte se enviará a «{newServer}» en lugar de a «{oldServer}». Continúa solo si tu administrador te dio esta dirección.',

  'settings.protection.title': 'Contraseña y protección',
  'settings.protection.description': 'Durante cuánto tiempo el broker no te pide la contraseña y cuándo los agentes necesitan tu permiso.',
  'settings.protection.retentionLabel': 'Plazo predeterminado de conservación de la contraseña',
  'settings.protection.askLabel': 'Preguntar la primera vez que se usa un elemento',
  'settings.protection.askHint':
    'El broker te pregunta antes de que un agente use un elemento por primera vez. Si la dirección del sitio coincide con la del elemento, no pregunta: la contraseña va solo a esa dirección.',
  'settings.protection.bindLabel': 'Vincular a la dirección del elemento',
  'settings.protection.bindHint': 'La contraseña se envía por la red solo al sitio indicado en el elemento.',
  'settings.protection.idleLabel': 'Bloquear por inactividad',
  'settings.protection.idleHint': 'La caja fuerte se bloquea si los agentes no han usado ningún elemento durante el tiempo elegido.',
  'settings.protection.policyInvalid': 'El archivo de restricciones del administrador está dañado. Por ahora solo está disponible «Hasta que reinicie el equipo».',
  'settings.unattended.title': 'Modo desatendido',
  'settings.unattended.description':
    'Para un equipo en el que los agentes trabajan sin nadie delante de la pantalla: los agentes obtienen contraseñas y tokens sin preguntarte.',
  'settings.unattended.stateOff': 'Las preguntas están activadas: respondes a cada solicitud.',
  'settings.unattended.stateOn': 'El modo desatendido está activado: los agentes obtienen secretos sin preguntarte.',
  'settings.unattended.endsAt': 'Termina {time}; después las preguntas vuelven solas.',
  'settings.unattended.endsNever': 'Sigue activado hasta que lo desactives.',
  'settings.unattended.risk':
    'Cualquier agente, y cualquier cosa que un agente lea (una página web, un archivo, un mensaje: inyección de prompts), puede extraer todos los secretos de la caja fuerte. Lo verás solo después, en el registro de actividad. Lo que se mantiene: la caja fuerte debe estar desbloqueada, el elemento debe existir, un elemento con direcciones solo se envía a esas direcciones, y las contraseñas siguen ocultas en la salida que ve el agente.',
  'settings.unattended.durationLabel': 'Durante cuánto tiempo',
  'settings.unattended.duration.1h': '1 hora',
  'settings.unattended.duration.24h': '24 horas',
  'settings.unattended.duration.7d': '7 días',
  'settings.unattended.duration.forever': 'Hasta que lo desactive',
  'settings.unattended.turnOn': 'Activar el modo desatendido…',
  'settings.unattended.turnOff': 'Volver a activar las preguntas',
  'settings.unattended.turnedOff': 'Las preguntas vuelven a estar activadas.',
  'settings.unattended.turnedOn': 'El modo desatendido está activado.',

  'settings.signal.title': 'Aviso de nuevas solicitudes',
  'settings.signal.description':
    'Si la ventana está cerrada, el broker muestra por sí mismo una notificación de Windows «Un agente espera tu respuesta». Aquí configuras el aviso para cuando la pestaña de la ventana está abierta.',
  'settings.signal.soundLabel': 'Sonido en una nueva solicitud',
  'settings.signal.soundHint': 'Dos pitidos cortos.',
  'settings.signal.notifyLabel': 'Notificación del navegador',
  'settings.signal.notifyHintDenied': 'El navegador bloqueó las notificaciones de esta página. Permítelas en los ajustes del sitio.',
  'settings.signal.notifyHint': 'Se muestra cuando la pestaña no está a la vista. El navegador pedirá permiso.',
  'settings.signal.unsupported': 'Este navegador no puede mostrar notificaciones.',
  'settings.signal.denied': 'El navegador no permitió las notificaciones. Permítelas para esta página en los ajustes del sitio de la barra de direcciones y vuelve a activar esta opción.',

  'settings.agents.title': 'Agentes',
  'settings.agents.description': 'Qué agentes de este equipo están conectados al broker.',
  'settings.wrap.title': 'Proteger la introducción de contraseñas en el navegador del agente',
  'settings.wrap.description':
    'Si un agente controla un navegador, el broker puede rellenar las contraseñas en las páginas por sí mismo sin mostrárselas al agente. El agente recoge el cambio tras reiniciarse.',
  'settings.updates.title': 'Actualizaciones',
  'settings.updates.description':
    'Las versiones nuevas del broker están firmadas por el desarrollador y el broker no instala un archivo sin firma. De forma predeterminada solo te avisa de que hay una versión nueva; la instalas tú.',
  'settings.updates.policySaved': 'Método de actualización guardado.',

  'settings.about.title': 'Acerca de',
  'settings.about.version': 'Versión',
  'settings.about.connected': 'Agentes conectados',
  'settings.about.found': 'Encontrados en este equipo',
  'settings.about.foundNone': 'no se encontró ninguno',
  'settings.about.limit': 'Límite del administrador',
  'settings.about.limitDays': {
    one: 'la contraseña se puede recordar como máximo {count} día',
    many: 'la contraseña se puede recordar como máximo {count} días',
    other: 'la contraseña se puede recordar como máximo {count} días',
  },
  'settings.about.limitSession': 'la contraseña se recuerda solo hasta que se reinicie el broker',
  'settings.expert.address': 'Dirección de la ventana: {address}. La ventana solo está disponible desde este equipo y su sesión vive en la memoria de la pestaña.',
  'settings.expert.commands':
    'Abre la ventana desde la línea de comandos: {open}. Estado: {status}. Bloqueo: {lock}.',
  'settings.expert.keyStore':
    'El broker no guarda la contraseña, sino una clave de acceso cifrada en el almacén protegido de claves del sistema. Su duración se configura arriba.',

  'settings.language.title': 'Idioma',
  'settings.language.description': 'El idioma de esta ventana. La elección se guarda en el broker, así que otras ventanas también la usan.',
  'settings.language.group': 'Idioma de la interfaz',
  'settings.language.system': 'Predeterminado del sistema',
  'settings.language.systemNow': 'ahora {language}',
  'settings.verifyUnavailable':
    'La confirmación del sistema está activada, pero este equipo no puede preguntarte en su pantalla, así que aquí se rechazan los cambios que reducen la protección y las respuestas que dejan pasar a un agente.',
  'settings.verification.title':
    'Confirmación del sistema operativo',
  'settings.verification.description':
    'Modo estricto opcional. Si está activado, el sistema operativo te pregunta en la pantalla de este equipo antes de que el inicio de sesión guardado salga del broker, antes de reducir una protección y antes de dejar pasar a un agente.',
  'settings.verification.label':
    'Preguntarme en la pantalla',
  'settings.verification.hint':
    'Desactivado por defecto: el broker confía en quien ha iniciado sesión en este equipo. El sistema pregunta con un PIN, una huella o la contraseña de la cuenta.',
  'settings.verification.limits':
    'Es un refuerzo opcional. Los procesos del mismo usuario en este equipo pueden leer el inicio de sesión guardado de todos modos, y mientras este modo está desactivado, un agente que se ejecuta como tú también puede cambiar estos ajustes. En equipos gestionados, usuarios separados o contenedores protegen mejor.',
  'settings.verification.pinned':
    'Tu administrador exige esta confirmación, así que aquí no se puede desactivar.',
  'settings.verification.turnedOn':
    'La confirmación del sistema está activada.',
  'settings.verification.turnedOff':
    'La confirmación del sistema está desactivada.',
} satisfies Dict;
