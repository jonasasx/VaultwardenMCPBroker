import type { Dict } from '../../index';

export default {
  'wizard.title': 'Conectar el broker',
  'wizard.intro': 'El broker permite que los agentes usen las contraseñas de tu caja fuerte sin mostrarles los valores. La configuración lleva un par de minutos.',
  'wizard.stepsLabel': 'Pasos de la configuración',
  'wizard.step.vault': 'Caja fuerte y contraseña',
  'wizard.step.agents': 'Agentes',
  'wizard.stepAnnounce': 'Paso {step} de {total}: {name}',

  'wizard.vault.title': 'Inicia sesión en la caja fuerte de contraseñas',
  'wizard.vault.text': 'Indica dónde se guardan tus contraseñas e introduce la contraseña de la caja fuerte. El broker comprueba la dirección antes de enviar la contraseña.',
  'wizard.vault.submit': 'Iniciar sesión en la caja fuerte',

  'wizard.agents.title': 'Conectar agentes',
  'wizard.agents.text': 'Los agentes que el broker encontró en este equipo. Un agente conectado puede usar elementos de la caja fuerte a través del broker.',
  'wizard.agents.unlockedDefault': 'La caja fuerte está desbloqueada.',
  'wizard.agents.noValues': 'Las contraseñas nunca se muestran a los agentes: el broker las introduce por sí mismo.',

  'wizard.check.title': 'Comprueba que todo funciona',
  'wizard.check.restart': 'Reinicia el agente: ciérralo y ábrelo de nuevo. Hasta que lo reinicies, no sabe nada del broker.',
  'wizard.check.ask': 'Pide al agente que haga algo con una contraseña de la caja fuerte, por ejemplo: «Abre el sitio e inicia sesión con mi elemento de la caja fuerte».',
  'wizard.check.approve': 'Aparecerá una solicitud aquí, en la página de inicio. Comprueba qué quiere hacer exactamente el agente y haz clic en «Permitir una vez».',
  'wizard.done': 'Ir a la página de inicio',
} satisfies Dict;
