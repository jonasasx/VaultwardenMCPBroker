import type { Dict } from '../../index';

export default {
  'wizard.title': 'Conectar o broker',
  'wizard.intro': 'O broker permite que os agentes usem as senhas do seu cofre sem mostrar os valores a eles. A configuração leva alguns minutos.',
  'wizard.stepsLabel': 'Etapas da configuração',
  'wizard.step.vault': 'Cofre e senha',
  'wizard.step.agents': 'Agentes',
  'wizard.stepAnnounce': 'Etapa {step} de {total}: {name}',

  'wizard.vault.title': 'Entrar no cofre de senhas',
  'wizard.vault.text': 'Informe onde as suas senhas ficam guardadas e digite a senha do cofre. O broker verifica o endereço antes de enviar a senha.',
  'wizard.vault.submit': 'Entrar no cofre',

  'wizard.agents.title': 'Conectar agentes',
  'wizard.agents.text': 'Os agentes que o broker encontrou neste computador. Um agente conectado pode usar itens do cofre por meio do broker.',
  'wizard.agents.unlockedDefault': 'O cofre está desbloqueado.',
  'wizard.agents.noValues': 'As senhas nunca são mostradas aos agentes: o broker as preenche por conta própria.',

  'wizard.check.title': 'Verifique se tudo funciona',
  'wizard.check.restart': 'Reinicie o agente: feche e abra novamente. Até ser reiniciado, ele não sabe da existência do broker.',
  'wizard.check.ask': 'Peça ao agente que faça algo com uma senha do cofre, por exemplo: “Abra o site e entre com o meu item do cofre.”',
  'wizard.check.approve': 'Uma solicitação aparecerá aqui, na página inicial. Verifique o que exatamente o agente quer fazer e clique em “Permitir uma vez”.',
  'wizard.done': 'Ir para a página inicial',
} satisfies Dict;
