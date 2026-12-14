import type { Dict } from '../../index';

export default {
  'unlock.submit': 'Desbloquear',
  'unlock.checking': 'Comprobando la dirección…',
  'unlock.wait': 'Espera {seconds} s',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'Introduce la contraseña de la caja fuerte',
  'unlock.validate.codeEmpty': 'Introduce el código de verificación',
  'unlock.validate.codeDigits': 'El código solo contiene dígitos',
  'unlock.codeLimit': 'El código fue incorrecto tres veces. Introduce de nuevo la contraseña de la caja fuerte y el broker solicitará un código nuevo.',

  // Second step: verification code
  'unlock.twofactor.title': 'Código de verificación',
  'unlock.twofactor.why': 'La caja fuerte te pide que confirmes por segunda vez que eres tú. Esto protege tu cuenta, no el broker. No necesitas introducir la contraseña de nuevo.',
  'unlock.twofactor.authenticatorHelp': 'Abre la aplicación de autenticación en tu teléfono e introduce el código de seis dígitos de esta caja fuerte.',
  'unlock.twofactor.emailHelp': 'La caja fuerte enviará un código a tu correo. Haz clic en «Enviar código por correo» y luego introdúcelo abajo.',
  'unlock.twofactor.methodLabel': 'Método de verificación',
  'unlock.twofactor.methodApp': 'Aplicación de autenticación',
  'unlock.twofactor.methodEmail': 'Código por correo',
  'unlock.twofactor.sendEmail': 'Enviar código por correo',
  'unlock.twofactor.resendEmail': 'Enviar el código de nuevo',
  'unlock.twofactor.emailSent': 'Código enviado. Revisa tu correo.',
  'unlock.twofactor.attempt': 'Intento {attempt} de {max}.',
  'unlock.twofactor.codeLabel': 'Código',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'Volver a la contraseña',
  'unlock.twofactor.confirm': 'Confirmar',

  // Errors with a next step
  'unlock.unsupported.hint': 'Qué hacer: inicia sesión en la caja fuerte desde un navegador, abre los ajustes de la cuenta, activa un código de una aplicación de autenticación o un código por correo y vuelve aquí.',
  'unlock.newDevice.hint': 'Qué hacer: abre el correo de la caja fuerte, confirma el dispositivo nuevo y haz clic en «{submit}» otra vez.',

  // Connect mode (setup wizard)
  'unlock.server.label': 'Dirección de la caja fuerte',
  'unlock.server.hintSuggested': 'La dirección la sugirió tu administrador. Si te dieron otra, cámbiala.',
  'unlock.server.hintExample': 'Por ejemplo, https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': '¿Dónde la encuentro?',
  'unlock.server.help': 'Tu administrador te dio la dirección de la caja fuerte de contraseñas, o está en la invitación. Suele tener este aspecto: https://vault.example.com. Si no tienes la dirección, pídesela a tu administrador.',
  'unlock.server.invalid': 'La dirección no es válida',
  'unlock.server.checkFailed': 'No se pudo comprobar la dirección',
  'unlock.server.continueAnyway': 'Continuar de todos modos',
  'unlock.email.label': 'Correo de la cuenta',
  'unlock.email.hint': 'El que usas para iniciar sesión en la caja fuerte.',
  'unlock.email.placeholder': 'nombre@example.com',

  // Password step
  'unlock.password.label': 'Contraseña de la caja fuerte',
  'unlock.password.forgotLabel': '¿Olvidaste la contraseña?',
  'unlock.password.forgot': 'El broker no conoce la contraseña y no puede recuperarla. Pregunta al administrador de la caja fuerte: puede ayudarte a restablecer el acceso.',
  'unlock.password.safeLabel': '¿Por qué es seguro introducir la contraseña aquí?',
  'unlock.password.safe': 'Esta página la abre el propio broker en tu equipo y no es accesible desde la red. La contraseña va solo a tu servidor de la caja fuerte y no se guarda en ningún sitio: ni en la ventana ni en el registro.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'La contraseña se enviará a otra dirección',
  'unlock.confirmServer.confirm': 'Enviar la contraseña a la nueva dirección',
  'unlock.confirmServer.cancel': 'Cancelar',
  'unlock.confirmServer.text': 'Vas a cambiar la dirección de la caja fuerte: la contraseña de la caja fuerte irá a «{url}» en lugar de a «{saved}». Continúa solo si tu administrador te dio esta dirección.',
} satisfies Dict;
