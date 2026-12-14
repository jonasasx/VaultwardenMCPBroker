import type { Dict } from '../../index';

export default {
  'unlock.submit': 'Разблокировать',
  'unlock.checking': 'Проверяем адрес…',
  'unlock.wait': 'Подождите {seconds} с',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'Введите пароль от хранилища',
  'unlock.validate.codeEmpty': 'Введите код подтверждения',
  'unlock.validate.codeDigits': 'Код состоит только из цифр',
  'unlock.codeLimit': 'Код не подошёл три раза. Введите пароль от хранилища заново, брокер запросит новый код.',

  // Second step: verification code
  'unlock.twofactor.title': 'Код подтверждения',
  'unlock.twofactor.why': 'Хранилище просит второй раз подтвердить, что это вы. Это защита вашей учётной записи, а не брокера. Пароль вводить заново не нужно.',
  'unlock.twofactor.authenticatorHelp': 'Откройте приложение-аутентификатор на телефоне и введите шестизначный код для этого хранилища.',
  'unlock.twofactor.emailHelp': 'Хранилище отправит код на вашу почту. Нажмите «Отправить код», затем введите его ниже.',
  'unlock.twofactor.methodLabel': 'Способ подтверждения',
  'unlock.twofactor.methodApp': 'Приложение-аутентификатор',
  'unlock.twofactor.methodEmail': 'Код по почте',
  'unlock.twofactor.sendEmail': 'Отправить код на почту',
  'unlock.twofactor.resendEmail': 'Отправить код ещё раз',
  'unlock.twofactor.emailSent': 'Код отправлен. Проверьте почту.',
  'unlock.twofactor.attempt': 'Попытка {attempt} из {max}.',
  'unlock.twofactor.codeLabel': 'Код',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'Назад к паролю',
  'unlock.twofactor.confirm': 'Подтвердить',

  // Errors with a next step
  'unlock.unsupported.hint': 'Что делать: войдите в хранилище в браузере, откройте настройки учётной записи, включите код из приложения-аутентификатора или код по почте и вернитесь сюда.',
  'unlock.newDevice.hint': 'Что делать: откройте письмо от хранилища, подтвердите новое устройство и нажмите «{submit}» ещё раз.',

  // Connect mode (setup wizard)
  'unlock.server.label': 'Адрес хранилища',
  'unlock.server.hintSuggested': 'Адрес предложил администратор. Если вам дали другой, замените его.',
  'unlock.server.hintExample': 'Например, https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'Где это взять?',
  'unlock.server.help': 'Адрес хранилища паролей вам дал администратор или он указан в приглашении. Обычно он выглядит как https://vault.example.com. Если адреса нет, спросите у администратора.',
  'unlock.server.invalid': 'Адрес записан неверно',
  'unlock.server.checkFailed': 'Не удалось проверить адрес',
  'unlock.server.continueAnyway': 'Всё равно продолжить',
  'unlock.email.label': 'Почта учётной записи',
  'unlock.email.hint': 'Та, с которой вы входите в хранилище.',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': 'Пароль от хранилища',
  'unlock.password.forgotLabel': 'Забыли пароль?',
  'unlock.password.forgot': 'Брокер не знает пароль и не может его восстановить. Обратитесь к администратору хранилища: он поможет сбросить доступ.',
  'unlock.password.safeLabel': 'Почему здесь безопасно вводить пароль?',
  'unlock.password.safe': 'Эта страница открыта самим брокером на вашем компьютере и недоступна из сети. Пароль уходит только на сервер вашего хранилища и нигде не сохраняется: ни в окне, ни в журнале.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'Пароль будет отправлен на другой адрес',
  'unlock.confirmServer.confirm': 'Отправить пароль на новый адрес',
  'unlock.confirmServer.cancel': 'Отмена',
  'unlock.confirmServer.text': 'Вы меняете адрес хранилища: пароль от хранилища уйдёт на «{url}», а не на «{saved}». Продолжайте, только если этот адрес вам дал администратор.',
} satisfies Dict;
