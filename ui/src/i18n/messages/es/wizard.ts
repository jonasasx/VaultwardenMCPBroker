import type { Dict } from '../../index';

export default {
  'wizard.title': 'Conectar el broker',
  'wizard.intro': 'El broker permite que los agentes usen las contraseñas de tu caja fuerte sin mostrarles los valores. La configuración lleva un par de minutos.',
  'wizard.stepsLabel': 'Pasos de la configuración',
  'wizard.step.vault': 'Caja fuerte y contraseña',
  'wizard.step.agents': 'Agentes',
  'wizard.step.requests': 'Solicitudes',
  'wizard.stepAnnounce': 'Paso {step} de {total}: {name}',

  'wizard.vault.title': 'Inicia sesión en la caja fuerte de contraseñas',
  'wizard.vault.text': 'Indica dónde se guardan tus contraseñas e introduce la contraseña de la caja fuerte. El broker comprueba la dirección antes de enviar la contraseña.',
  'wizard.vault.submit': 'Iniciar sesión en la caja fuerte',

  'wizard.agents.title': 'Conectar agentes',
  'wizard.agents.text': 'Los agentes que el broker encontró en este equipo. Un agente conectado puede usar elementos de la caja fuerte a través del broker.',
  'wizard.agents.unlockedDefault': 'La caja fuerte está desbloqueada.',
  'wizard.agents.noValues': 'Las contraseñas nunca se muestran a los agentes: el broker las introduce por sí mismo.',
  'wizard.next': 'Continuar',

  'wizard.check.title': 'Comprueba que todo funciona',
  'wizard.check.restart': 'Reinicia el agente: ciérralo y ábrelo de nuevo. Hasta que lo reinicies, no sabe nada del broker.',
  'wizard.check.ask': 'Pide al agente que haga algo con una contraseña de la caja fuerte, por ejemplo: «Abre el sitio e inicia sesión con mi elemento de la caja fuerte».',
  'wizard.check.approve': 'Aparecerá una solicitud aquí, en la página de inicio. Comprueba qué quiere hacer exactamente el agente y haz clic en «Permitir una vez».',
  'wizard.requests.title': '¿Cómo se deben tratar las solicitudes?',
  'wizard.requests.text':
    'Cuando un agente quiere usar una contraseña de la caja fuerte, el broker puede preguntarte cada vez o dejar pasar todo sin preguntar.',
  'wizard.requests.defaultNotice':
    'El modo desatendido está preseleccionado. Elige «Preguntarme en cada solicitud» si quieres responder tú mismo a las solicitudes.',
  'wizard.requests.group': 'Tratamiento de las solicitudes',
  'wizard.requests.ask': 'Preguntarme en cada solicitud',
  'wizard.requests.askHint':
    'Ves qué quiere hacer exactamente el agente y respondes: permitir una vez, siempre (para un sitio) o denegar. Puedes cambiarlo más tarde en los ajustes.',
  'wizard.requests.never': 'No preguntarme nunca',
  'wizard.requests.neverHint':
    'Modo desatendido: los agentes obtienen secretos sin preguntarte. Para un equipo en el que los agentes trabajan sin nadie delante de la pantalla. Puedes volver a activar las preguntas en cualquier momento.',
  'wizard.done': 'Ir a la página de inicio',
  'wizard.step.updates': 'Actualizaciones',
  'wizard.updates.title': '¿Cómo se deben gestionar las actualizaciones?',
  'wizard.updates.text':
    'Las versiones nuevas del broker están firmadas por el desarrollador. El broker puede limitarse a avisarte de que hay una versión nueva o instalarla por sí solo.',
  'wizard.updates.group': 'Gestión de las actualizaciones',
  'wizard.updates.notifyHint': 'La versión nueva aparece en la página de inicio y la instalas con un clic cuando quieras. Recomendado.',
  'wizard.updates.autoHint':
    'Las versiones nuevas se instalan sin preguntarte, así que código que no has visto se ejecuta junto a tu caja fuerte. Actívalo solo si confías en el canal de publicación.',
} satisfies Dict;
