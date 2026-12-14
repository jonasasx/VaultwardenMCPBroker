import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'Как обновлять',
  'updates.policy.auto': 'Ставить автоматически',
  'updates.policy.notify': 'Только сообщать',
  'updates.policy.off': 'Не проверять',
  'updates.policy.autoHelp': 'Брокер сам проверяет обновления, скачивает подписанную версию и ставит её, когда нет неотвеченных запросов агентов.',
  'updates.policy.notifyHelp': 'Брокер проверяет обновления и сообщает о них. Ставить версию вы будете сами кнопкой «Обновить сейчас». Обязательные обновления ставятся сами.',
  'updates.policy.offHelp': 'Брокер не обращается за обновлениями. Проверить вручную можно кнопкой «Проверить сейчас».',

  // State line
  'updates.status.unchecked': 'Проверка ещё не выполнялась.',
  'updates.status.upToDate': 'Установлена последняя версия.',
  'updates.status.upToDateChecked': 'Установлена последняя версия. Проверено {date}.',
  'updates.status.available': 'Доступна версия {version}.',
  'updates.status.availableChecked': 'Доступна версия {version}. Проверено {date}.',
  'updates.status.availableForced': 'Доступна версия {version}. Она обязательна: ваша версия больше не поддерживается.',
  'updates.status.applying': 'Идёт обновление до версии {version}. Брокер перезапустится, окно на несколько секунд потеряет связь.',
  'updates.status.error': 'Не удалось проверить обновления.',
  'updates.status.errorChecked': 'Не удалось проверить обновления. Проверено {date}.',

  // Result of the last update
  'updates.result.applied': '{date}: обновлено с версии {from} до {to}.',
  'updates.result.rolledBack': '{date}: обновление до версии {to} не удалось, возвращена версия {from}.',
  'updates.result.failed': '{date}: обновление до версии {to} не удалось.',

  // Settings section
  'updates.currentVersion': 'Установленная версия',
  'updates.checkNow': 'Проверить сейчас',
  'updates.updateNow': 'Обновить сейчас',
  'updates.waitApprovals': 'Кнопка станет доступна, когда вы ответите на запросы агентов.',
  'updates.consent.title': 'Хранилище заблокируется',
  'updates.consent.confirm': 'Обновить и заблокировать',
  'updates.consent.text': 'Пароль сейчас хранится только в памяти брокера. После обновления брокер перезапустится и забудет его: агенты не смогут пользоваться записями, пока вы не введёте пароль от хранилища снова.',

  // Banner on the home page
  'updates.banner.released': 'Вышла версия {version}.',
  'updates.banner.forced': 'Она обязательна: ваша версия больше не поддерживается.',
  'updates.banner.install': 'Установить её можно в настройках.',
  'updates.banner.open': 'Открыть настройки',
} satisfies Dict;
