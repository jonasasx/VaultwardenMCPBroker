import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'Главная',
  'home.pending.title': 'Ждут вашего решения',
  'home.pending.emptyTitle': 'Сейчас ничего не ждёт ответа',
  'home.pending.emptyText': 'Когда агенту понадобится запись из хранилища, запрос появится здесь, а окно откроется само.',
  'home.recent.title': 'Последние действия',
  'home.recent.viewAll': 'Весь журнал',
  'home.recent.emptyTitle': 'Пока ничего не происходило',
  'home.recent.emptyText': 'Здесь появятся обращения агентов к записям и ваши ответы.',

  // Status card: unlocked
  'home.status.until.date': 'до {date}',
  'home.status.until.restart': 'до перезапуска брокера',
  'home.status.unlockedTitle': 'Хранилище разблокировано {until}',
  'home.status.unlockedNote': 'Готово: хранилище разблокировано {until}. Потом брокер попросит пароль от хранилища снова.',
  'home.status.agentsOnline': {
    one: 'на связи {count} агент',
    few: 'на связи {count} агента',
    many: 'на связи {count} агентов',
    other: 'на связи {count} агента',
  },
  'home.status.noAgents': 'агенты сейчас не подключены',
  'home.status.lockNow': 'Заблокировать сейчас',
  'home.status.shorten': 'Сократить срок',
  'home.status.weakened': 'Защита ослаблена',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': 'брокер не спрашивает вас, когда агент берёт запись впервые',
  'home.status.weakenedAnyHost': 'пароль можно отправить на любой адрес, а не только на адрес записи',
  'home.status.weakenedFix': 'Включить защиту в настройках',

  // Status card: locked
  'home.status.restoring': 'Восстанавливаем доступ к хранилищу…',
  'home.status.needPassword': 'Нужен пароль от хранилища',
  'home.status.lockedLead': 'Хранилище заблокировано: агенты не могут пользоваться записями, их запросы отклоняются.',
  'home.status.restoringDetail': 'Брокер проверяет сохранённый вход на сервере. Это займёт несколько секунд.',
  'home.status.agentStopped': 'Агент остановился',
  'home.status.agentStoppedItem': '{agent} не смог получить пароль для «{item}»: хранилище заблокировано.',
  'home.status.agentStoppedNoItem': '{agent} не смог получить пароль: хранилище заблокировано.',
  'home.status.agentStoppedHint': 'Введите пароль от хранилища, затем попросите агента повторить.',

  // Dialog: shorten the retention period
  'home.term.title': 'Сократить срок хранения пароля',
  'home.term.current': 'Сейчас пароль запомнен {until}. Здесь срок можно только сократить. Чтобы продлить его, заблокируйте хранилище и введите пароль заново: там же выбирается новый срок.',
  'home.term.label': 'Запомнить пароль не дольше (срок считается от последнего ввода пароля)',
  'home.term.memoryOnly': 'Пароль запомнен только до перезапуска брокера. Короче срока нет.',
  'home.term.lockAndRelogin': 'Заблокировать и ввести пароль заново',
  'home.term.cancel': 'Отмена',
  'home.lockConfirm.title': 'Заблокировать хранилище?',
  'home.lockConfirm.confirm': 'Заблокировать',
  'home.lockConfirm.text': 'Агенты не смогут пользоваться записями, пока вы снова не введёте пароль от хранилища. Там же можно выбрать новый срок.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'Если агент уже был запущен, перезапустите его: закройте и откройте снова, тогда он увидит брокера.',
  'home.agents.state.connected': 'Подключён',
  'home.agents.state.notConnected': 'Найден, не подключён',
  'home.agents.state.repair': 'Нужно починить подключение',
  'home.agents.state.notInstalled': 'Не найден',
  'home.agents.state.manual': 'Нужен ручной шаг',
  'home.agents.state.unavailable': 'Недоступно',
  'home.agents.foundRestart': 'Найден, перезапустите агента',
  'home.agents.connect': 'Подключить',
  'home.agents.repair': 'Починить подключение',
  'home.agents.disconnect': 'Отключить',
  'home.agents.hubNote': 'Состояние определено по списку подключений Agent Hub на этом компьютере. Убрать подключение можно только в самом Agent Hub.',
  'home.agents.copyConfig': 'Скопировать запись',
  'home.agents.copied': 'Скопировано',
  'home.agents.copyFailed': 'Не удалось скопировать. Выделите текст вручную и скопируйте его',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'Подходящих инструментов нет',
  'home.wrap.expertIntro': 'Команды, которые брокер оборачивает:',
} satisfies Dict;
