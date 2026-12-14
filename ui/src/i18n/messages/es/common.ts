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
  'common.risk.explain': 'Para confirmar que eres tú, introduce el código que se muestra abajo. El código es válido durante 2 minutos.',
  'common.risk.stale': 'El código anterior caducó o se introdujo mal. Se muestra uno nuevo.',
  'common.risk.codeLabel': 'Código de confirmación',
  'common.risk.enterCode': 'Introduce el código',
  'common.risk.keep': 'Mantener activado',
} satisfies Dict;
