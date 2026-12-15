import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'Cómo actualizar',
  'updates.policy.auto': 'Instalar automáticamente',
  'updates.policy.notify': 'Solo avisar',
  'updates.policy.off': 'No comprobar',
  'updates.policy.autoHelp':
    'El broker busca actualizaciones, descarga la versión firmada y la instala por sí solo cuando no hay solicitudes de agentes esperando. El código nuevo se ejecuta entonces sin tu confirmación: actívalo solo si confías en el canal de publicación.',
  'updates.policy.notifyHelp':
    'Es la opción predeterminada. El broker busca actualizaciones y te avisa, y tú instalas la versión con un clic. Una actualización obligatoria también se muestra, pero nunca se instala sin ti.',
  'updates.policy.offHelp': 'El broker no busca actualizaciones. Puedes comprobarlo a mano con el botón «Comprobar ahora».',

  // State line
  'updates.status.unchecked': 'Todavía no se ha hecho ninguna comprobación.',
  'updates.status.upToDate': 'Tienes la última versión.',
  'updates.status.upToDateChecked': 'Tienes la última versión. Comprobado el {date}.',
  'updates.status.available': 'Está disponible la versión {version}.',
  'updates.status.availableChecked': 'Está disponible la versión {version}. Comprobado el {date}.',
  'updates.status.availableForced': 'Está disponible la versión {version}. Es obligatoria: tu versión ya no es compatible.',
  'updates.status.applying': 'Actualizando a la versión {version}. El broker se reiniciará y la ventana perderá la conexión durante unos segundos.',
  'updates.status.error': 'No se pudo buscar actualizaciones.',
  'updates.status.errorChecked': 'No se pudo buscar actualizaciones. Último intento: {date}.',
  'updates.checking': 'Buscando actualizaciones…',
  'updates.downloading': 'Descargando la versión {version} y comprobando su firma…',

  // Result of the last update
  'updates.result.applied': '{date}: actualizado de la versión {from} a la {to}.',
  'updates.result.rolledBack': '{date}: la actualización a la versión {to} falló y se restauró la versión {from}.',
  'updates.result.failed': '{date}: la actualización a la versión {to} falló.',

  // Settings section
  'updates.currentVersion': 'Versión instalada',
  'updates.checkNow': 'Comprobar ahora',
  'updates.updateNow': 'Actualizar ahora',
  'updates.waitApprovals': 'El botón estará disponible cuando respondas a las solicitudes de los agentes.',
  'updates.consent.title': 'La caja fuerte se bloqueará',
  'updates.consent.confirm': 'Actualizar y bloquear',
  'updates.consent.text': 'Ahora la contraseña se conserva solo en la memoria del broker. Tras la actualización, el broker se reinicia y la olvida: los agentes no podrán usar elementos hasta que introduzcas de nuevo la contraseña de la caja fuerte.',

  // Banner on the home page
  'updates.banner.released': 'Ya está disponible la versión {version}.',
  'updates.banner.forced': 'Es obligatoria: tu versión ya no es compatible.',
  'updates.banner.install': 'El broker no la instala por sí solo.',
  'updates.banner.open': 'Abrir los ajustes',
  'updates.banner.installNow': 'Instalar actualización',
  'updates.banner.installing': 'Instalando…',
} satisfies Dict;
