import type { Dict } from '../../index';

export default {
  'settings.title': 'Настройки',
  'settings.byAgentNotice': 'Это окно открыл процесс агента, поэтому менять защиту здесь нельзя. Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск».',

  'settings.vault.title': 'Хранилище',
  'settings.vault.description': 'Откуда брокер берёт пароли и токены для агентов.',
  'settings.vault.serverLabel': 'Адрес хранилища',
  'settings.vault.serverHint': 'Например, https://vault.example.com',
  'settings.vault.serverHelpLabel': 'Где взять адрес хранилища?',
  'settings.vault.serverHelp': 'Адрес вам дал администратор или он указан в приглашении в хранилище. Если его нет, спросите у администратора.',
  'settings.vault.emailLabel': 'Почта учётной записи',
  'settings.vault.lockFirst':
    'Чтобы сменить адрес или почту, сначала заблокируйте хранилище. Брокер забудет пароль: агенты не смогут пользоваться записями, пока вы не введёте его снова.',
  'settings.vault.lockNow': 'Заблокировать сейчас',
  'settings.vault.save': 'Сохранить',
  'settings.vault.saved': 'Хранилище сохранено. Чтобы им пользоваться, разблокируйте его на главной странице.',
  'settings.vault.locked': 'Хранилище заблокировано. Чтобы продолжить, введите пароль от хранилища на главной странице.',
  'settings.vault.changeTitle': 'Пароль будет отправляться на другой адрес',
  'settings.vault.changeConfirm': 'Сменить адрес',
  'settings.vault.changeBody':
    'Вы меняете адрес хранилища: пароль от хранилища будет отправляться на «{newServer}», а не на «{oldServer}». Продолжайте, только если этот адрес вам дал администратор.',

  'settings.protection.title': 'Пароль и защита',
  'settings.protection.description': 'Как долго не спрашивать пароль и когда агентам нужно ваше разрешение.',
  'settings.protection.retentionLabel': 'Срок хранения пароля по умолчанию',
  'settings.protection.askLabel': 'Спрашивать при первом использовании записи',
  'settings.protection.askHint':
    'Брокер спросит вас, прежде чем агент впервые воспользуется записью. Для сайта, адрес которого совпадает с адресом записи, вопрос не задаётся: пароль уходит только на этот адрес.',
  'settings.protection.bindLabel': 'Привязка к адресу записи',
  'settings.protection.bindHint': 'Пароль уходит в сеть только на сайт, указанный в записи.',
  'settings.protection.idleLabel': 'Автоблокировка при бездействии',
  'settings.protection.idleHint': 'Хранилище заблокируется, если агенты не пользовались записями указанное время.',
  'settings.protection.policyInvalid': 'Файл ограничений администратора повреждён, пока доступен только срок «Пока не перезагружу компьютер».',
  'settings.unattended.title': 'Режим без присмотра',
  'settings.unattended.description':
    'Для компьютера, на котором агенты работают без человека у экрана: агенты получают пароли и токены, не спрашивая вас.',
  'settings.unattended.stateOff': 'Вопросы включены: вы отвечаете на каждый запрос.',
  'settings.unattended.stateOn': 'Режим без присмотра включён: агенты получают секреты, не спрашивая вас.',
  'settings.unattended.endsAt': 'Он закончится {time}, после этого вопросы вернутся сами.',
  'settings.unattended.endsNever': 'Он будет включён, пока вы его не выключите.',
  'settings.unattended.risk':
    'Любой агент и всё, что агент читает (веб-страница, файл, сообщение: prompt injection), может забрать все секреты, которые есть в хранилище. Вы узнаете об этом только из журнала. Остаётся в силе: хранилище должно быть разблокировано, запись должна существовать, запись с адресами уходит только на эти адреса, а пароли по-прежнему скрыты из вывода, который видит агент.',
  'settings.unattended.durationLabel': 'На какой срок',
  'settings.unattended.duration.1h': '1 час',
  'settings.unattended.duration.24h': '24 часа',
  'settings.unattended.duration.7d': '7 дней',
  'settings.unattended.duration.forever': 'Пока я не выключу',
  'settings.unattended.turnOn': 'Включить режим без присмотра…',
  'settings.unattended.turnOff': 'Вернуть вопросы',
  'settings.unattended.turnedOff': 'Вопросы снова включены.',
  'settings.unattended.turnedOn': 'Режим без присмотра включён.',

  'settings.signal.title': 'Сигнал о новых запросах',
  'settings.signal.description':
    'Если окно закрыто, брокер сам покажет уведомление Windows «Агент ждёт вашего ответа». Здесь настраивается сигнал, пока вкладка с окном открыта.',
  'settings.signal.soundLabel': 'Звук при новом запросе',
  'settings.signal.soundHint': 'Два коротких сигнала.',
  'settings.signal.notifyLabel': 'Уведомление браузера',
  'settings.signal.notifyHintDenied': 'Браузер запретил уведомления для этой страницы. Разрешите их в настройках сайта.',
  'settings.signal.notifyHint': 'Показывается, когда вкладка не на виду. Браузер спросит разрешение.',
  'settings.signal.unsupported': 'Этот браузер не умеет показывать уведомления.',
  'settings.signal.denied': 'Браузер не разрешил уведомления. Разрешите их для этой страницы в настройках сайта в адресной строке и включите снова.',

  'settings.agents.title': 'Агенты',
  'settings.agents.description': 'Какие агенты на этом компьютере подключены к брокеру.',
  'settings.wrap.title': 'Защитить ввод паролей в браузере агента',
  'settings.wrap.description':
    'Если агент управляет браузером, брокер может подставлять пароли в страницы сам, не показывая их агенту. Агент подхватит изменение после перезапуска.',
  'settings.updates.title': 'Обновления',
  'settings.updates.description':
    'Новые версии брокера подписывает разработчик, неподписанный файл брокер не ставит. По умолчанию он только сообщает, что вышла новая версия, а устанавливаете её вы сами.',
  'settings.updates.policySaved': 'Способ обновления сохранён.',

  'settings.about.title': 'О программе',
  'settings.about.version': 'Версия',
  'settings.about.connected': 'Агентов на связи',
  'settings.about.found': 'Найдены на компьютере',
  'settings.about.foundNone': 'не найдены',
  'settings.about.limit': 'Ограничение администратора',
  'settings.about.limitDays': {
    one: 'пароль можно запомнить не больше чем на {count} дн.',
    few: 'пароль можно запомнить не больше чем на {count} дн.',
    many: 'пароль можно запомнить не больше чем на {count} дн.',
    other: 'пароль можно запомнить не больше чем на {count} дн.',
  },
  'settings.about.limitSession': 'пароль запоминается только до перезапуска брокера',
  'settings.expert.address': 'Адрес окна: {address}. Окно доступно только с этого компьютера, а его сессия живёт в памяти вкладки.',
  'settings.expert.commands': 'Открыть окно из командной строки: {open}. Состояние: {status}. Заблокировать: {lock}.',
  'settings.expert.keyStore': 'Брокер хранит не пароль, а зашифрованный ключ доступа в защищённом хранилище Windows; срок его жизни задаётся выше.',

  'settings.language.title': 'Язык',
  'settings.language.description': 'Язык этого окна. Выбор сохраняется в брокере, поэтому другие окна используют тот же язык.',
  'settings.language.group': 'Язык интерфейса',
  'settings.language.system': 'Как в системе',
  'settings.language.systemNow': 'сейчас {language}',
  'settings.verifyUnavailable':
    'Подтверждение системой включено, но этот компьютер не может спросить вас на своём экране, поэтому изменения, ослабляющие защиту, и ответы, которые пускают агента, здесь отклоняются.',
  'settings.verification.title':
    'Подтверждение операционной системой',
  'settings.verification.description':
    'Необязательный строгий режим. Когда он включён, операционная система спрашивает вас на экране этого компьютера: перед тем как сохранённый вход уйдёт из брокера, перед ослаблением защиты и перед тем, как пустить агента.',
  'settings.verification.label':
    'Спрашивать меня на экране',
  'settings.verification.hint':
    'По умолчанию выключено: брокер доверяет тому, кто вошёл в этот компьютер. Система спрашивает PIN-код, отпечаток пальца или пароль учётной записи.',
  'settings.verification.limits':
    'Это необязательное усиление защиты. Процессы того же пользователя на этом компьютере всё равно могут прочитать сохранённый вход, а пока режим выключен, агент, запущенный от вашего имени, может менять и эти настройки. На управляемых компьютерах надёжнее отдельные пользователи или контейнеры.',
  'settings.verification.pinned':
    'Администратор требует это подтверждение, поэтому здесь его нельзя выключить.',
  'settings.verification.turnedOn':
    'Подтверждение системой включено.',
  'settings.verification.turnedOff':
    'Подтверждение системой выключено.',
} satisfies Dict;
