import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'No hay conexión con el broker de este equipo. Puede que se haya detenido. Cierra la ventana y abre «Vaultwarden MCP Broker» desde el menú Inicio.',
  'errors.timeout': 'El broker no respondió a tiempo. Inténtalo de nuevo.',
  'errors.unauthorized': 'Cierra la ventana y abre «Vaultwarden MCP Broker» desde el menú Inicio.',
  'errors.badToken':
    'El enlace de inicio de sesión caducó: funciona durante medio minuto y solo una vez. Cierra la ventana y abre «Vaultwarden MCP Broker» desde el menú Inicio.',
  'errors.generic': 'No funcionó. Inténtalo de nuevo y, si el error continúa, copia abajo los detalles para soporte.',
  'errors.form.serverRequired': 'Introduce la dirección de la caja fuerte',
  'errors.form.serverInvalid': 'La dirección del servidor no es válida',
  'errors.form.serverHttps': 'La dirección del servidor debe empezar por https://',
  'errors.form.emailRequired': 'Introduce tu correo',
  'errors.form.emailInvalid': 'La dirección de correo no es válida',
} satisfies Dict;
