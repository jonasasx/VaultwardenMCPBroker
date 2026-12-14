import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'Нет связи с брокером на этом компьютере. Возможно, он остановлен. Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск».',
  'errors.timeout': 'Брокер не ответил вовремя. Попробуйте ещё раз.',
  'errors.unauthorized': 'Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск».',
  'errors.badToken':
    'Ссылка для входа устарела: она действует полминуты и только один раз. Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск».',
  'errors.generic': 'Не получилось. Повторите действие, а если ошибка останется, скопируйте сведения для поддержки ниже.',
  'errors.form.serverRequired': 'Введите адрес хранилища',
  'errors.form.serverInvalid': 'Адрес сервера записан неверно',
  'errors.form.serverHttps': 'Адрес сервера должен начинаться с https://',
  'errors.form.emailRequired': 'Введите почту',
  'errors.form.emailInvalid': 'Почта записана неверно',
} satisfies Dict;
