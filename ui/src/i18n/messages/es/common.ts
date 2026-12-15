import type { Dict } from '../../index';

export default {
  'common.close': 'Cerrar',
  'common.cancel': 'Cancelar',
  'common.retry': 'Reintentar',
  'common.loading': 'Cargando…',
  'common.expertTitle': 'Para usuarios avanzados',
  'common.password.show': 'Mostrar contraseña',
  'common.password.hide': 'Ocultar contraseña',
  'common.support.copy': 'Copiar los detalles para soporte',
  'common.support.copied': 'Detalles copiados',
  'common.support.copyFailed': 'No se pudo copiar. Díselo a tu administrador: «{code}».',
  'common.risk.askOnFirstUse.title': '¿Desactivar la pregunta la primera vez que se usa un elemento?',
  'common.risk.askOnFirstUse.text':
    'Ahora mismo un agente no puede usar un elemento hasta que lo permitas. Si desactivas la pregunta, cualquier agente de este equipo podrá usar cualquier elemento de la caja fuerte sin que lo sepas. Desactívala solo si confías en todos los agentes que se ejecutan aquí.',
  'common.risk.askOnFirstUse.confirm': 'Desactivar de todos modos',
  'common.risk.bindHost.title': '¿Desactivar la vinculación a la dirección del elemento?',
  'common.risk.bindHost.text':
    'Ahora mismo el broker entrega la contraseña a una solicitud de red solo para el sitio indicado en el elemento. Si desactivas la vinculación, un agente podrá enviar la contraseña del elemento a cualquier dirección, incluso a una que no es tuya. Desactívala solo si entiendes para qué la necesitas.',
  'common.risk.bindHost.confirm': 'Desactivar de todos modos',
  'common.risk.unattended.title': '¿Activar el modo desatendido?',
  'common.risk.unattended.text':
    'Los agentes obtendrán cualquier contraseña, token o clave de la caja fuerte sin preguntarte, y las solicitudes dejarán de aparecer. Un agente, o cualquiera que logre poner un texto delante de un agente (una página web, un archivo, un mensaje: inyección de prompts), puede extraer todos los secretos de la caja fuerte. Lo verás solo después, en el registro de actividad. La comprobación de la dirección de los elementos que tienen dirección sigue activa. Actívalo solo en un equipo donde nadie esté delante de la pantalla para responder.',
  'common.risk.unattended.confirm': 'Activar el modo desatendido',
  'common.risk.unattended.keep': 'Seguir preguntando',
  'common.risk.keep': 'Mantener activado',
  'common.risk.updateAuto.title': '¿Instalar las actualizaciones automáticamente?',
  'common.risk.updateAuto.text':
    'Las versiones nuevas se instalarán sin preguntarte. Entonces quien firma las versiones decide qué se ejecuta junto a tu caja fuerte. Sin esto, el broker solo te avisa de que hay una versión nueva.',
  'common.risk.verifySystem':
    'Después de que confirmes aquí, el sistema te preguntará una vez más en la pantalla de este equipo (PIN, huella o contraseña).',
  'common.risk.verifyChallenge':
    'Después de que confirmes aquí, se abrirá en la pantalla de este equipo un cuadro de diálogo con un código. Lo escribirás aquí.',
  'common.risk.verifyUnavailable': 'Este equipo no puede preguntarte en su pantalla, así que el broker rechazará este cambio.',
  'common.verify.waitingTitle': 'Confirma en este equipo',
  'common.verify.waitingText': 'El sistema te pide que confirmes. Mira la pantalla de este equipo: puede pedirte el PIN, la huella o la contraseña.',
  'common.verify.codeTitle': 'Escribe el código del cuadro de diálogo',
  'common.verify.codeText':
    'Hay un cuadro de diálogo con un código abierto en la pantalla de este equipo. Escribe el código aquí para confirmar. Si no lo iniciaste tú, cierra el cuadro y no hagas nada.',
  'common.verify.codeLabel': 'Código del cuadro de diálogo',
  'common.verify.triesLeft': 'Intentos restantes: {count}.',
  'common.verify.submit': 'Confirmar',
  'common.verify.cancelled': 'No confirmado. No se cambió nada.',
  'common.risk.updateAuto.confirm': 'Instalar automáticamente',
  'common.risk.updateAuto.keep': 'Solo avisar',
  'common.risk.userVerification.title': '¿Desactivar la confirmación del sistema?',
  'common.risk.userVerification.text':
    'Ahora el sistema operativo te pregunta en la pantalla antes de que el inicio de sesión guardado salga del broker, antes de reducir una protección y antes de dejar pasar a un agente. Si lo desactivas, estos pasos se hacen sin preguntar y un proceso que se ejecuta como tú también puede cambiar la protección. Desactívalo solo en un equipo en el que confíes en todo lo que se ejecuta con tu cuenta.',
  'common.risk.userVerification.confirm': 'Desactivar de todos modos',
} satisfies Dict;
