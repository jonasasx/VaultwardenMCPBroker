# API окна управления демона брокера

Контракт между демоном (`crates/daemon`, `src/http.rs`) и интерфейсом окна. Вход для разработчика интерфейса: всё, что нужно для экранов «подключение и разблокировка», «состояние», «подтверждения», «журнал», «настройки», «решения “всегда”», «подключённые агенты». Архитектура и модель угроз — в [daemon.md](daemon.md).

Тексты ошибок (`error.message`) русские и показываются пользователю как есть. Коды (`error.code`) стабильны: по ним интерфейс выбирает поведение.

## Как окно попадает в демон

1. Демон слушает только `127.0.0.1`. Порт 47821; занят — любой свободный. Фактический порт лежит в `daemon.json` рядом с данными (`http_port`) и в ответе `GET /api/status` (`window.port`).
2. Окно открывает демон. Пользователь запускает его из меню «Пуск» → «Vaultwarden MCP Broker» (или командой `vaultwarden-mcp-broker open` в своём терминале); команда просит демона по IPC (`open_window`), демон сам запускает браузер (`ShellExecute`), а токен входа попадает только в аргумент этого запуска: ни команда, ни кто-либо ещё токена и адреса с ним не получает (в релизной сборке нет ни `open --no-browser`, ни метода, который отдаёт адрес). Демон открывает окно и по своей инициативе, когда ждёт подтверждение или хранилище заблокировано; если окно не открыто, а агент ждёт ответа, он ещё показывает системное уведомление «Агент ждёт вашего ответа: <агент> просит доступ к записи «<запись>»» (Windows; клик по нему открывает окно на запросах; в тексте нет значений и команд). Адрес в браузере: `http://127.0.0.1:<порт>/#token=<64 hex>&view=<вид>`. `view`: `status` (по умолчанию), `unlock`, `approvals`.
   Запрос окна **отклоняется** (`window_forbidden`, текст «Окно нужно открыть самому: меню «Пуск» → «Vaultwarden MCP Broker»»), если среди родительских процессов вызывающего найден распознанный агент (Claude Code, Codex, Qwen Code; та же цепочка, что в `GET /api/connections`). Отказ пишется в журнал с агентом. Выбор и остаточный риск — в [daemon.md](daemon.md), раздел «Окно и агент».
3. Страница `/` (статика, без токена) читает фрагмент, **сразу убирает его из адреса** (`history.replaceState`) и обменивает токен на сессию: `POST /api/session {"token": "..."}`. Токен одноразовый и живёт **30 с**. Ответ несёт идентификатор сессии **в теле** (`{"result": "ok", "session": "<64 hex>"}`); cookie нет (SB-07: cookie уходит на любой порт `127.0.0.1`). Страница держит идентификатор только в памяти вкладки и шлёт его заголовком `X-Broker-Session` в каждом запросе. Сессия живёт 12 часов и не переживает обновление страницы; потом (или после обновления) любой вызов отвечает 401, и страница показывает «Окно устарело: закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»». Каждая выдача токена и каждое создание сессии пишутся в журнал (`tool: window`) с агентом-инициатором, если он есть.
4. Без заголовка `X-Broker-Session` (или с чужим значением; cookie не принимаются) любой `/api/*`, кроме `POST /api/session`, отвечает 401.
5. Изменения, которые ослабляют защиту (`ask_on_first_use=false`, `bind_host=false`) и смена адреса сервера, требуют окна, которое открыл пользователь, а не агент (`window_opened_by_agent` пуст), и свежей сессии не старше 10 минут; подробности у `PUT /api/settings`.

Страница обязана опрашивать API: `GET /api/status` каждые 3–5 секунд. Пока страница опрашивает (последний вызов не старше 20 с), демон считает окно открытым и не открывает браузер сам. Список подтверждений — `GET /api/approvals` в том же цикле.

## Требования к запросам (проверяются на каждом вызове)

| Проверка | Правило | Отказ |
|---|---|---|
| Host | `127.0.0.1:<порт>` или `localhost:<порт>`, иначе нельзя (защита от DNS rebinding) | 403 `forbidden_host` |
| Origin | если есть, должен быть `http://127.0.0.1:<порт>` или `http://localhost:<порт>`; у `POST`, `PUT`, `DELETE` обязателен (браузер ставит его сам у `fetch`) | 403 `forbidden_origin` |
| Sec-Fetch-Site | если есть, только `same-origin` или `none` | 403 `forbidden_origin` |
| Content-Type | у запросов с телом только `application/json` | 415 `unsupported_media_type` |
| Размер тела | не больше 64 КиБ | 413 `too_large` |
| Сессия | заголовок `X-Broker-Session` с идентификатором из тела ответа `POST /api/session`; cookie не принимаются. Предварительный запрос `OPTIONS` (его шлёт браузер чужой странице, которая хочет отправить этот заголовок) получает 403 `forbidden_origin` без `Access-Control-*` | 401 `unauthorized` |

Все ответы (статика и API) несут `Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, `X-Frame-Options: DENY`. Следствия для интерфейса: никакого inline-скрипта и inline-стиля, никаких внешних адресов (шрифты, CDN, аналитика), `fetch` только на свой источник. Статика: интерфейс из `ui/dist` встраивается в бинарник при сборке (`build.rs`, `src/assets.rs`; `VW_MCP_BROKER_UI_DIR` включает раздачу с диска только в отладочной сборке (feature `dev-env`), релиз его игнорирует); маршруты интерфейса (`/log`, `/settings`, …) отдают `index.html`, файл с расширением, которого нет, — 404. Без `ui/dist` отдаётся заглушка из `crates/daemon/web/`. Устройство интерфейса — [ui.md](ui.md).

## Формат ошибок

```json
{"error": {"code": "invalid_field", "message": "Почта записана неверно", "field": "email"}}
```

`field` есть только у ошибок поля.

## Эндпоинты

### `POST /api/session` — вход по токену

Запрос: `{"token": "<из фрагмента адреса>"}`. Ответ 200: `{"result": "ok", "session": "<64 hex>"}`, без `Set-Cookie`. Ошибка: 401 `bad_token` — «Ссылка для входа недействительна или уже использована. Откройте «Vaultwarden MCP Broker» из меню «Пуск»».

### `DELETE /api/session` — выход

Ответ 200: `{"result": "ok"}`. Сессия перестаёт действовать.

### `GET /api/status`

```json
{
  "state": "unlocked",
  "lock_reason": null,
  "expires_at": "2026-12-19T10:15:00Z",
  "retention_days": 7,
  "memory_only": false,
  "restore_pending": false,
  "server": "https://vault.example.com",
  "email": "user@example.com",
  "configured": true,
  "version": "0.1.0",
  "pending_approvals": 0,
  "clients": 2,
  "agents": [
    {"id": "claude-code", "name": "Claude Code", "found": true},
    {"id": "codex", "name": "Codex", "found": true},
    {"id": "qwen-code", "name": "Qwen Code", "found": false}
  ],
  "capabilities": {"clients": true, "wrap": true},
  "policy": {"max_retention_days": 30, "choices": [0, 1, 3, 7, 14, 30], "invalid": false, "default_server": "https://vault.example.com"},
  "window": {"port": 47821},
  "protection": {"ask_on_first_use": true, "bind_host": true},
  "window_opened_by_agent": null,
  "tamper_notice": null
}
```

| Поле | Значение |
|---|---|
| `state` | `unlocked` или `locked` |
| `lock_reason` | при `locked`: `not_unlocked` (с запуска демона не разблокировали и сохранённого ключа нет), `manual`, `expired` (срок ключа истёк), `auth_failed` (сервер отклонил сохранённый ключ: сменён мастер-пароль, выход из учётки, отозван токен), `idle` (автоблокировка), `tampered` (сохранённый ключ повреждён или подменён), `server_unreachable` (ключ цел, сервер недоступен, демон повторяет попытку раз в минуту); при `unlocked` — `null` |
| `expires_at` | конец срока хранения, RFC 3339 UTC; `null` у режима «до перезапуска брокера» |
| `retention_days` | выбранный срок, `0` — «до перезапуска брокера»; `null` при `locked` |
| `memory_only` | ключ только в памяти, на диске его нет |
| `restore_pending` | ключ сохранён, демон ждёт сервер |
| `server`, `email` | подключённая учётка (при `locked` — из настроек) |
| `configured` | заданы и сервер, и почта |
| `agents` | агенты, найденные на машине по каталогам настроек (`~/.claude`, `~/.codex`, `~/.qwen`); признак `found` — каталог есть. Для подключения и состояния — `GET /api/clients` |
| `capabilities` | что умеет эта сборка демона: `clients` — подключение агентов, `wrap` — обёртка чужих MCP-серверов. `false` — скрыть соответствующие экраны (маршруты отвечают 503 `unavailable`) |
| `clients` | число сейчас подключённых процессов `vaultwarden-mcp-broker mcp`/`wrap` |
| `window_opened_by_agent` | `null` или id агента (`claude-code`, …), если окно этой сессии открыл агент. Если не `null`, показать предупреждение: «Это окно открыл агент, а не вы» и не предлагать ослабление защиты. В релизной сборке демон не открывает окно для агента, поле нужно как страховка, если проверка цепочки процессов обойдена |
| `tamper_notice` | `null` или русский текст: при запуске демон нашёл `settings.json` и/или `decisions.json` изменёнными не через демон (контрольная сумма не сошлась). Настройки сброшены к безопасным значениям, решения «Всегда» удалены. Показать на видном месте; пока демон не перезапущен, текст остаётся |
| `protection` | состояние защиты из настроек: `ask_on_first_use`, `bind_host`. Хотя бы одно `false` — показать на главной метку «Защита ослаблена» |
| `policy` | потолок срока хранения из `policy.json` администратора; `choices` — допустимые значения для списка в форме; `invalid` — файл политики повреждён, действует только `0`; `default_server` — адрес сервера, который форма подключения предлагает, пока ничего не сохранено (пустая строка — не задан или значение недопустимо) |

Показ «Разблокировано до <дата>» — из `expires_at`, местное время браузера.

### `POST /api/unlock` — разблокировка (два шага при 2FA)

Первый вызов, пароль:

```json
{"server": "https://vault.example.com", "email": "user@example.com",
 "password": "…", "retention_days": 7}
```

`server` и `email` можно опустить: берутся из настроек. Адрес, отличный от сохранённого, требует `"confirm_server_change": true` (см. таблицу ошибок): пароль от хранилища уйдёт на новый адрес. `retention_days` — одно из `choices` из `/api/status` (по умолчанию из настроек, 7).

Ответ 200, 2FA не нужна:

```json
{"result": "unlocked", "warning": null, "status": { …тот же объект, что в GET /api/status… }}
```

`warning` — строка, если вход не удалось сохранить на диск и хранилище разблокировано только до остановки брокера («Не удалось сохранить вход на диск: хранилище разблокировано до остановки брокера»). Показать пользователю.

Ответ 200, нужна 2FA:

```json
{"result": "twofactor_required", "providers": ["authenticator", "email"],
 "attempt": 1, "retry": false, "message": "Введите код подтверждения"}
```

Демон держит начатый вход 120 с и **пароль второй раз не требует**. Второй вызов, код:

```json
{"twofactor": {"provider": "authenticator", "code": "123456"}}
```

Ответы: `unlocked` (как выше), либо снова `twofactor_required` с `"retry": true`, `"attempt": 2`, `"message": "Код не подошёл. Введите код ещё раз"` (до трёх попыток; потом 422 `invalid_credentials`). Пользователь выбирает способ (`authenticator` — приложение, `email` — код по почте); для `email` страница сначала вызывает `POST /api/unlock/email`. Можно прислать пароль и код одним вызовом (`password` и `twofactor` вместе).

Пароль и код стираются из памяти демона сразу после использования, в журнал не попадают. Страница очищает поле пароля после ответа в любом случае.

Ошибки:

| HTTP | `code` | Текст |
|---|---|---|
| 400 | `invalid_field` (`server`) | «Адрес сервера должен начинаться с https://» / «Адрес сервера записан неверно» / «Сервер задал слабые параметры шифрования пароля от хранилища …» (PBKDF2 меньше 100 000 проходов, Argon2id меньше 2 проходов или 16 МиБ; администратор может разрешить `allow_weak_kdf` в `policy.json`) |
| 409 | `confirmation_required` (`server`) | «Пароль от хранилища будет отправлен на «…», а сохранённый адрес сервера — «…». Подтвердите смену адреса»: в запросе `server` отличается от сохранённого. Повторить с `"confirm_server_change": true` после явного подтверждения пользователем |
| 403 | `session_opened_by_agent` | окно открыл агент, смена адреса сервера в нём отключена |
| 400 | `invalid_field` (`email`) | «Почта записана неверно» |
| 400 | `invalid_field` (`retention_days`) | «Срок хранения не больше N дн. (ограничение администратора)» |
| 400 | `invalid_field` (`password`) | «Введите пароль от хранилища» |
| 400 | `invalid_field` (`twofactor.provider`) | «Способ подтверждения: authenticator или email» |
| 400 | `invalid_field` (`twofactor`) | «Этот способ подтверждения для учётной записи не включён» |
| 409 | `no_pending_unlock` | «Вход не начат или истёк. Введите пароль от хранилища заново» (код прислан без пароля, а начатого входа нет) |
| 422 | `invalid_credentials` | «Неверный пароль от хранилища или код подтверждения» |
| 422 | `twofactor_unsupported` | «На учётной записи включён способ подтверждения, который брокер не поддерживает. Включите код из приложения-аутентификатора или код по почте» (WebAuthn, Duo, YubiKey не поддержаны) |
| 422 | `new_device` | «Сервер просит подтвердить новое устройство. Подтвердите вход по почте и повторите» |
| 429 | `rate_limited` | «Слишком много попыток ввода пароля. Подождите N с и повторите» + заголовок `Retry-After` |
| 502 | `server_unreachable` | «Сервер хранилища недоступен. Проверьте адрес сервера и сеть» |
| 500 | `internal` | «Внутренняя ошибка брокера. Повторите действие» |

Ограничение: 5 попыток ввода пароля в минуту на весь демон. Считается каждый вызов с паролем (верный или нет); второй шаг с кодом не считается. После успешного входа адрес сервера и почта сохраняются в настройках.

### `POST /api/unlock/email` — отправить код по почте

Тело `{}`. Нужен начатый вход, ждущий код. Ответ 200: `{"result": "sent"}`. Ошибки: 409 `no_pending_unlock`, 502 `server_unreachable`.

### `POST /api/server/check` — проверить адрес сервера

Запрос `{"server": "https://vault.example.com"}`. Демон спрашивает сервер, что это, **не отправляя ни пароль, ни настоящую почту**: `GET /api/config`, а если сервер отвечает не так, как Bitwarden-совместимые, `prelogin` с вымышленным адресом. Ответ 200:

```json
{"result": "ok", "reachable": true, "kind": "vaultwarden", "version": "2025.12.0",
 "message": "Сервер найден: это хранилище паролей Vaultwarden"}
```

`kind`: `vaultwarden`, `bitwarden` (другой совместимый сервер, «Сервер найден и похож на хранилище паролей Bitwarden») или `unknown` (отвечает, но не похож: «Сервер отвечает, но не похож на хранилище паролей. Проверьте адрес»). Сервер не отвечает (адрес, сеть, сертификат): тоже 200, `reachable: false`, `kind: null`, «Сервер не отвечает. Проверьте адрес и подключение к сети (для сервера в закрытой сети нужен VPN)». Адрес не проходит проверку (`https://` или `http` на loopback): 400 `invalid_field` (`server`). Не больше 12 проверок в минуту (429 `rate_limited`). Страница вызывает проверку при отправке формы подключения и не продолжает, если сервер не найден, пока человек не подтвердит.

### `POST /api/lock` — заблокировать сейчас

Тело `{}`. Стирает ключ из памяти и с диска (`session.bin`, энтропия). Ответ 200: `{"result": "locked", "status": {…}}`; в статусе `lock_reason: "manual"`.

### `PUT /api/retention` — сократить срок

Запрос `{"days": 1}`. Срок отсчитывается от последнего ввода пароля от хранилища и **только сокращается**: новое значение даёт конец срока раньше текущего. `0` переводит ключ в режим «до перезапуска брокера» (файл на диске удаляется). Если новый конец уже в прошлом, хранилище блокируется. Ответ 200: `{"result": "ok", "status": {…}}`.

| HTTP | `code` | Текст |
|---|---|---|
| 400 | `invalid_field` (`days`) | «Такого срока хранения нет» / «Срок можно только сократить; чтобы продлить, разблокируйте хранилище заново» / «Ключ хранится только в памяти: срок нельзя продлить без ввода пароля» |
| 409 | `locked` | «Хранилище заблокировано» |

### `GET /api/approvals` — ожидающие подтверждения

```json
{"approvals": [{
  "id": "9f2c41aa7be0d311",
  "client": "claude-code",
  "agent": "claude-code",
  "item": "Tracker example",
  "fields": ["password"],
  "host": "tracker.example.test",
  "action": "http_request",
  "scope": "http:tracker.example.test",
  "method": "GET",
  "path": "/api/v1/issue/{{vw:Tracker example:field:issue}}",
  "command_preview": null,
  "file_path": null,
  "template_preview": null,
  "always_allowed": true,
  "host_mismatch": false,
  "record_hosts": ["tracker.example.test"],
  "created": "2026-12-12T18:10:03Z",
  "expires_at": "2026-12-12T18:12:03Z",
  "seconds_left": 97,
  "total_seconds": 300
}]}
```

| Поле | Что показать |
|---|---|
| `client` | агент, как он назвался (`clientInfo.name` MCP или `--client`) |
| `agent` | агент, найденный демоном по цепочке родительских процессов; подсказка, не доказательство личности; `null`, если в цепочке нет известного агента. Показывать рядом, если не `null` и отличается от `client` |
| `item`, `fields` | запись и поля, которые вызов использует |
| `action` | `http_request`, `exec`, `write_file`, `mcp_tool` |
| `host` | хост запроса (только `http_request`) |
| `scope` | область решения «всегда»: `http:<хост>`, `exec`, `write_file`, `mcp:<имя>` |
| `method` | `http_request`: метод; иначе `null` |
| `path` | `http_request`: путь **как набрал агент**, без query; плейсхолдеры остались `{{vw:…}}`, значений нет; иначе `null` |
| `command_preview` | `exec`: команда как набрана, первые 300 символов (`…` в конце, если обрезана); у `mcp_tool` — имя инструмента и аргументы так же; иначе `null` |
| `file_path`, `template_preview` | `write_file`: путь и первые 300 символов шаблона с нераскрытыми плейсхолдерами; иначе `null` |
| `always_allowed` | можно ли ответить «Всегда». `true` только у `http_request` к хосту; у `exec`, `write_file` и `mcp_tool` (область `mcp:*`) `false`: кнопку «Всегда» не показывать, остаются «Один раз» и «Запретить» |
| `host_mismatch` | `http_request`: у записи есть адреса, и ни один не совпал с адресом запроса (схема, хост, порт). Бывает, если привязка к адресу выключена или агент просит не тот сайт: показать жёлтую плашку «адрес не совпадает с адресом записи», «Всегда» не предлагать |
| `record_hosts` | хосты из адресов записи (до трёх, без дублей; `*.хост` для шаблона), чтобы написать «в записи указан: …» |
| `seconds_left`, `total_seconds` | сколько осталось до отказа по таймауту и сколько ждёт запрос всего (300 с); последние 30 с окно показывает красным |

Показывать нужно всё, что есть: пользователь решает по методу и пути, по тексту команды, по файлу и шаблону, а не по названию записи. Значений секретов в карточке нет и быть не может: поля берутся из аргументов агента до подстановки. Список от старых к новым. Через 5 минут (300 с) запрос исчезает, агент получает отказ с причиной «пользователь не ответил на запрос в окне брокера»; в журнале `decision: timeout`.

### `POST /api/approvals/{id}` — ответить

Запрос `{"decision": "allow_once" | "allow_always" | "deny"}`. «Один раз» действует на один вызов агента (все поля одной записи в этом вызове). «Всегда» сохраняется для пары (агент, запись, область) в `decisions.json` и отзывается через `DELETE /api/decisions/{id}`. Ответ 200: `{"result": "ok"}`. Ошибки: 404 `not_found` — «Запрос уже обработан или истёк»; 400 `invalid_field` (`decision`) — «Решение: allow_once, allow_always или deny». Решение `allow_always` для запроса с `always_allowed: false` (`exec`, `write_file`, область `mcp:*`) отклоняется: 400 `invalid_field` (`decision`), «Для команды, записи файла и вызова инструмента «Всегда» недоступно: разрешите «Один раз» или запретите»; запрос остаётся в очереди. Прежние решения «Всегда» для таких областей демон при запуске удаляет из `decisions.json`.

### `GET /api/audit?since=<RFC 3339>&limit=<1..1000>` — журнал

Новые сверху, строго новее `since`, не больше `limit` (по умолчанию 200, потолок 1000). `since` в адресе кодируйте (`:` как `%3A`). Ошибки: 400 `invalid_field` (`since` — «Время в формате 2026-12-12T10:00:00Z», `limit` — «Число от 1 до 1000»).

```json
{"events": [
  {"t": "2026-12-12T18:10:09.123Z", "tool": "http_request", "client": "claude-code",
   "agent": "claude-code", "method": "GET", "host": "tracker.example.test", "path": "/api/v1/myself",
   "placeholders": ["Tracker example:password"], "decision": "allow_once", "status": "ok", "http_status": 200, "ms": 212},
  {"t": "2026-12-12T18:10:07Z", "tool": "approval", "client": "claude-code", "agent": "claude-code",
   "action": "http_request", "host": "tracker.example.test", "placeholders": ["Tracker example:password"],
   "decision": "allow_once", "status": "ok", "note": "http:tracker.example.test"}
]}
```

Поля события те же, что у движка (`t`, `client`, `tool`, `method`, `host`, `path`, `placeholders`, `decision`, `status`, `http_status`, `error`, `at`, `ref`, `shell`, `command_sha256`, `command_len`, `exit`, `timed_out`, `bytes`, `sha256`, `overwritten`, `ms`, `note`); отсутствующие поля не передаются. Демон добавляет `agent`. Значения секретов и тела запросов в журнале отсутствуют.

`tool` и их смысл:

| `tool` | Источник | Что означает |
|---|---|---|
| `http_request`, `exec`, `write_file`, имя инструмента обёрнутого MCP | движок | вызов; `decision`: `uri_match` (хост совпал с URI записи), `ask_off`, `allow_once`, `allow_always_stored`, `allow_always`, `deny`, `no_secrets` |
| `approval` | демон | решение по запросу: `decision` = `allow_once`, `allow_always`, `deny`, `timeout`, `revoked`; `status` = `ok`, `denied`, `timeout`; `note` — область; отказ по хосту: `decision: deny`, `error: "denied host"` |
| `vault` | демон | `note`: `unlock retention_days=N`, `lock`, `expired`, `auth_failed`, `idle_lock`, `tampered`, `restored`, `restore_server_unreachable`, `restore_timeout`, `unlock_failed`, `retention days=N`, `save_failed` |
| `settings` | демон | смена `ask_on_first_use` или `bind_host` |
| `window` | демон | выдача токена входа (`note: login token issued`, `via`: `open` по просьбе пользователя, `auto` по инициативе демона, `dev` в тестовой сборке), создание сессии окна (`note: window session created`), отказ открыть окно агенту (`status: denied`, `note: open refused…`); поле `agent` — агент-инициатор, если он есть. Токены в журнал не пишутся |
| `integrity` | демон | при запуске файл настроек или решений не сошёлся с контрольной суммой: сброс |
| `ipc` | демон | отказ процессу, который не является брокером (`error: "peer image mismatch"`, `pid`) |
| `daemon` | демон | `start`, `stop` |

Файлы журнала хранятся 90 дней; запрос охватывает всё, что есть.

### `GET /api/settings`, `PUT /api/settings`

```json
{"settings": {"server": "https://vault.example.com", "email": "user@example.com",
  "retention_days": 7, "ask_on_first_use": true, "bind_host": true, "idle_lock_minutes": 0},
 "policy": {"max_retention_days": 30, "choices": [0, 1, 3, 7, 14, 30], "invalid": false},
 "retention_choices": [0, 1, 3, 7, 14, 30]}
```

`PUT` принимает любое подмножество полей `settings` (отсутствующие остаются) плюс служебные `confirm_code` и `confirm_server_change`; ответ — как у `GET`.

| Поле | Смысл | По умолчанию |
|---|---|---|
| `server` | адрес Vaultwarden: `https://…` (http только для localhost) | пусто |
| `email` | почта учётки | пусто |
| `retention_days` | срок, предлагаемый в форме разблокировки | 7 |
| `ask_on_first_use` | спрашивать при первом использовании записи агентом | включено |
| `bind_host` | значение уходит по HTTP только на хост из URI записи | включено |
| `idle_lock_minutes` | заблокировать после N минут без использования (`0` — выключено, 1–1440) | 0 |

Файл `policy.json` администратора (`%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json`): `max_retention_days`, `allow_weak_kdf` (по умолчанию `false`) и `default_server` (адрес Vaultwarden, который форма подключения предлагает, пока сервер не сохранён; проходит ту же проверку, что адрес сервера, иначе игнорируется). Пока `allow_weak_kdf` выключен, демон отказывается входить на сервер, который объявил PBKDF2 меньше 100 000 проходов или Argon2id меньше 2 проходов и 16 МиБ (см. ошибку `invalid_field` у `/api/unlock`).

Ошибки: 400 `invalid_field` для `server`, `email`, `retention_days` («Срок хранения пароля: 0, 1, 3, 7, 14, 30. Администратор разрешил не больше N дн.»), `idle_lock_minutes` («Автоблокировка: от 1 до 1440 минут или 0, чтобы выключить»); 409 `locked_required` — «Чтобы сменить сервер или почту, сначала заблокируйте хранилище» (при разблокированном хранилище); 500 `internal` — «Не удалось сохранить настройки». **Ослабление защиты** (`ask_on_first_use` с `true` на `false`, `bind_host` с `true` на `false`) демон принимает только так:

1. Окно открыл пользователь, не агент (`window_opened_by_agent: null`), иначе 403 `session_opened_by_agent`: «Это окно открыл агент, а не вы: здесь такие изменения отключены. Закройте окно и откройте его сами: меню «Пуск» → «Vaultwarden MCP Broker»».
2. Сессия не старше 10 минут, иначе 403 `fresh_session_required` («… Закройте окно и откройте его заново: меню «Пуск» → «Vaultwarden MCP Broker»»).
3. Одноразовый код: страница вызывает `POST /api/settings/confirm` (тело `{}`), получает `{"code": "123456", "expires_in": 120}`, **показывает код пользователю в диалоге подтверждения**, пользователь вводит его, страница шлёт `PUT` с `"confirm_code": "123456"`. Без кода 409 `confirmation_required`, неверный, просроченный или использованный код 403 `invalid_confirm_code`. Код привязан к сессии, живёт 120 с, после трёх неверных попыток аннулируется. `POST /api/settings/confirm` сам отвечает 403 по пунктам 1 и 2.

Усиление защиты (`true`) и остальные поля кода не требуют. Выбор «код в окне, а не повторный ввод мастер-пароля»: демон не хранит пароль и проверить его без входа на сервер не может (при включённой 2FA вход требует ещё и код), поэтому защита опирается на окно, которое открыл человек, и свежесть сессии, а код защищает от одного неосторожного клика и от скрипта, который не читает ответ. Агент, у которого есть сессия окна, код получит так же, как страница: полагаться на код как на барьер нельзя, барьер — отказ открыть окно агенту (раздел «Окно и агент» в [daemon.md](daemon.md)).

**Смена адреса сервера** (`server` при уже сохранённом непустом): только при заблокированном хранилище (иначе 409 `locked_required`), окно не агента (403 `session_opened_by_agent`) и подтверждение: без `"confirm_server_change": true` — 409 `confirmation_required` (`field: server`), текст называет старый и новый адрес. Страница показывает диалог «Пароль от хранилища будет отправляться на <новый адрес>» и повторяет запрос с флагом.

### `GET /api/decisions`, `DELETE /api/decisions/{id}` — решения «всегда»

```json
{"decisions": [{"id": "a1b2c3d4e5f6", "client": "claude-code", "item": "Tracker example",
  "scope": "http:tracker.example.test", "decision": "allow_always", "created": "2026-12-12T18:10:07Z"}]}
```

`DELETE` отзывает: следующий вызов агента спросит снова. Ответ 200 `{"result": "ok"}`, неизвестный `id` — 404 `not_found` («Такого решения нет»).

### `GET /api/connections` — подключённые процессы

```json
{"connections": [{"id": 3, "pid": 14872, "image": "vaultwarden-mcp-broker.exe", "agent": "claude-code",
  "parents": ["node.exe", "claude.exe", "explorer.exe"], "args": ["mcp"],
  "connected_at": "2026-12-12T17:55:00Z", "last_request": "2026-12-12T18:10:09Z"}]}
```

Это процессы `vaultwarden-mcp-broker mcp` и `vaultwarden-mcp-broker wrap`, держащие соединение с демоном. `agent` — по цепочке родителей (`claude.exe` → `claude-code`, `codex` → `codex`, `qwen` → `qwen-code`; интерпретатор `node`/`python` распознаётся по аргументам, например `...\@anthropic-ai\claude-code\cli.js`). Службы и оболочки (`svchost`, `cmd`, `powershell`, `conhost`) и сам брокер пропускаются, подъём заканчивается на `services`, `wininit`, `explorer`. Не узнан никто — `null`, а не имя случайного процесса. Если клиент назвался сам (`--client`), берётся его значение. `args` — аргументы командной строки клиента (первые 8).

Список подключённых процессов — `/api/connections`: имя `/api/clients` занято списком агентов.

### `GET /api/clients` — агенты на этой машине

Агенты, к которым брокера можно подключить: Claude Code, Codex и Qwen Code. Состояние читается из настроек агентов (без запуска их программ), версия — командой `<агент> --version`, результат кэшируется на 2 минуты.

```json
{"clients": [
  {"id": "claude-code", "name": "Claude Code", "installed": true, "connected": true,
   "version": "2.1.78", "reason": null, "state": "connected", "manual": null},
  {"id": "qwen-code", "name": "Qwen Code", "installed": false, "connected": false,
   "version": null, "reason": "Программа не найдена на этом компьютере", "state": "not_installed", "manual": null}
]}
```

| `state` | Что показать |
|---|---|
| `connected` | «Подключён», кнопка «Отключить» |
| `not_connected` | «Не подключён», кнопка «Подключить» |
| `repair` | запись брокера устарела (другой путь к программе): кнопка «Подключить» её обновит; `reason` объясняет |
| `not_installed` | «Не найден на этом компьютере», кнопок нет; `reason` — текст |
| `unavailable` | настройки агента не прочитаны или имя `vaultwarden-mcp-broker` занято чужой записью (брокер её не трогает); `reason` — текст |
| `manual` | агент, который подключается только вручную (сейчас таких нет): показать `reason` и поле с `manual.text` с кнопкой «Скопировать» |

Порядок: `claude-code`, `codex`, `qwen-code`.

### `POST /api/clients/{id}/connect`, `POST /api/clients/{id}/disconnect`

Тело `{}`. `id` — из списка. Демон сам запускает официальную команду агента (`claude mcp add --scope user vaultwarden-mcp-broker -- <путь к брокеру> mcp`, `codex mcp add …`, `qwen mcp add …`; отключение — `mcp remove`), ждёт её не дольше 45 с и перечитывает настройки агента: успех — только если запись действительно появилась (исчезла). Повторное подключение запись не дублирует; запись `vaultwarden-mcp-broker`, которая не принадлежит брокеру, не удаляется и не заменяется.

Ответ 200:

```json
{"result": "connected", "message": "Claude Code подключён к брокеру. Перезапустите Claude Code, чтобы он увидел брокера",
 "client": { …объект из GET /api/clients… }}
```

`result`: `connected`, `already_connected`, `repaired` (устаревшая запись заменена), `disconnected`, `not_connected` (отключать было нечего). `message` показывать как есть.

| HTTP | `code` | Когда |
|---|---|---|
| 404 | `unknown_client` | такого `id` нет |
| 409 | `not_installed` | программа агента не найдена |
| 409 | `name_taken` | имя `vaultwarden-mcp-broker` занято чужой записью |
| 409 | `manual_required` | агент подключается только вручную (`manual` из списка) |
| 409 | `unsupported` | агент не поддерживает операцию |
| 502 | `cli_failed` | команда агента завершилась с ошибкой; в `message` её вывод в безопасном виде (одна строка, до 300 знаков, без управляющих символов, профиль пользователя заменён на `~`) |
| 502 | `not_registered` | команда прошла, но записи в настройках агента нет |
| 502 | `config_unreadable` | файл настроек агента не читается |
| 504 | `cli_timeout` | команда не завершилась за 45 с и остановлена |
| 503 | `unavailable` | сборка без подключения агентов (`capabilities.clients: false`) |

Выполнять команды агентов может только этот маршрут (запрос из окна, с сессией). Имя агента проверяется по фиксированному списку, путь к программе брокера берётся у самого демона, аргументы из запроса не принимаются.

### `GET /api/wrap` — серверы, которые можно защитить

Режим «Защитить ввод паролей в Playwright MCP и других»: у агента уже есть локальный MCP-сервер, брокер оборачивает его командой `vaultwarden-mcp-broker wrap -- <исходная команда>`. Список строится по настройкам агентов (пользовательский уровень); удалённые серверы (по URL) и запись самого брокера в него не входят.

```json
{"servers": [
  {"id": "claude-code:playwright", "agent": "claude-code", "agent_name": "Claude Code",
   "name": "playwright", "label": "Playwright MCP (браузер)", "command": "npx @playwright/mcp@latest",
   "wrapped": false, "supported": true, "reason": null}
]}
```

`command` — команда без значений: аргументы, похожие на секреты (`--token …`, `KEY=…`), заменены на «…», переменные окружения не показываются. `supported: false` — обернуть нельзя, `reason` — почему (сейчас: Qwen Code). Пустой список — показать «Подходящих серверов нет».

### `POST /api/wrap` — включить или выключить обёртку

```json
{"id": "claude-code:playwright", "enabled": true}
```

Перед изменением исходная запись сохраняется (закрытый файл `wrap-backups.json` в каталоге данных); затем демон удаляет запись и создаёт её заново командой агента с обёрткой. Любой сбой возвращает исходную запись; в ошибке сказано, получилось ли. `enabled: false` возвращает исходную запись (по резервной копии или, если её нет, по команде внутри обёртки).

Ответ 200: `{"result": "wrapped" | "already_wrapped" | "unwrapped" | "already_unwrapped", "message": "…"}`. Ошибки — как у подключения, плюс 400 `invalid` (неверный `id` или имя записи), 404 `not_found` (записи нет). Агент подхватывает изменение после перезапуска: `message` об этом говорит.

## Что интерфейс должен делать

- **Блокировка и разблокировка.** `locked` → форма разблокировки (сервер, почта, пароль, срок из `policy.choices`, по умолчанию 7 или `settings.retention_days`); при `twofactor_required` — выбор способа и поле кода; `unlocked` → «Разблокировано до <дата>» (или «до перезапуска брокера» при `memory_only`), кнопки «Заблокировать» и «Сократить срок».
- **Причина блокировки.** Показать по `lock_reason`: `expired` — «Срок хранения пароля истёк, введите пароль от хранилища»; `auth_failed` — «Сервер не принял сохранённый вход (сменён пароль или выполнен выход). Введите пароль от хранилища»; `tampered` — «Сохранённый вход повреждён и удалён. Введите пароль от хранилища»; `server_unreachable` — «Сервер недоступен, брокер повторяет попытку»; `idle` — «Заблокировано после простоя».
- **Подтверждения.** Карточка запроса: кто (`client`), что (`item`, `fields`), куда (`host` или действие), три кнопки: «Один раз», «Всегда» (для пары агент-запись-область), «Запретить»; обратный отсчёт по `seconds_left`. Логин (`username`) секретом не считается, пароль, токен, заметки, TOTP скрыты — эти значения интерфейсу не передаются вообще.
- **Агенты.** Экран «Подключение»: список из `GET /api/clients`, у каждого состояние, версия и кнопка по таблице `state`; после нажатия показывать `message`, при ошибке — `error.message`. Для агента с состоянием `manual` — текст `manual.text` и кнопка «Скопировать». Раздел «Защитить ввод паролей в Playwright MCP и других» — `GET /api/wrap`, флажки по `wrapped`, по умолчанию всё выключено; показывать, только если `capabilities.wrap`.
- **Журнал.** Таблица из `/api/audit`: время, агент, инструмент, запись и поле (`placeholders`), хост, решение, статус; значений нет.
- **Пароль.** Поле `type=password`, `autocomplete=off`, очистка после каждого ответа; значение не писать в `localStorage`, адрес и консоль.
- **Ошибки.** Показывать `error.message`; поле с ошибкой подсвечивать по `error.field`; на 401 показать «Окно устарело» с текстом «Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»» (команда `vaultwarden-mcp-broker open` — только в блоке «Для опытных»).

## IPC терминала (`cli_*`)

Команды `vaultwarden-mcp-broker unlock`, `watch`, `approve`, `log`, `decisions`, `settings`, `status`, `send`, `receive` ([cli.md](cli.md)) говорят с демоном по тому же каналу IPC, что `mcp` и `open`, методами `cli_*`, без HTTP-сессии окна. Контракт окна (`/api/*`) не меняется; окно и терминал видят одно состояние (одно хранилище, одна очередь подтверждений, одни настройки, один журнал). Кадры и проверка клиента — как у остальных методов ([daemon.md](daemon.md), «IPC»).

В параметры каждого метода клиент добавляет `tty: {"stdin": bool, "stdout": bool}`. Ответ об ошибке несёт `error: {code, message, data}`; `message` русский, для человека, `data` объект (поле `field`, фраза `phrase`, риск `risk`, вид подтверждения `kind`).

| Метод | Параметры | Ответ | Условие |
|---|---|---|---|
| `cli_status` | нет | как `GET /api/status` плюс `mode`, `windows.browser_open`, `windows.terminals_watching`, `clients`, `protection`, `policy` | чтение |
| `cli_approvals` | `watch?` | `approvals[]` (поля как `GET /api/approvals`), `state`, `expires_at` | чтение; с `watch: true` нужен человек, помечает терминал наблюдателем |
| `cli_approve` | `id`, `decision`: `allow_once`, `allow_always`, `deny` | `result: ok`; `not_found`, если запрос обработан; «всегда» отклоняется, если для запроса его нет | человек |
| `cli_log` | `since?`, `limit?` 1–1000, `agent?`, `result?` `ok`/`denied`/`error` | `events[]` | чтение |
| `cli_decisions` | нет | `decisions[]` | чтение |
| `cli_decision_revoke` | `id` или `all: true` | `revoked` | человек |
| `cli_settings_get` | нет | `settings`, `headless_now`, `policy`, `retention_choices` | чтение |
| `cli_settings_set` | `key`, `value`, `confirm_phrase?`, `confirm_server_change?` | как `cli_settings_get`; ошибки `confirmation_required` (`data.kind`: `phrase` или `server_change`) и `invalid_confirm_phrase` | человек |
| `cli_server_check` | `server` | как `POST /api/server/check` | человек |
| `cli_unlock` | `server?`, `email?`, `password?`, `retention_days?`, `twofactor?: {provider, code}`, `password_stdin?`, `confirm_server_change?` | `result`: `unlocked` или `twofactor_required` (`providers`, `attempt`, `retry`) | человек; при `password_stdin` терминал не требуется |
| `cli_unlock_email` | нет | `result: sent` | человек |
| `cli_export` | `days?` | `blob` (base64): сессия для другой машины | человек, хранилище разблокировано |
| `cli_send_begin` | нет | `state` | человек (терминал нужен): проверка до запуска ssh |
| `cli_receive_begin` | нет | `state`, `max_retention_days` | человек, терминал не нужен (канал ssh) |
| `cli_import` | `blob`, `days?` | `result: unlocked`, `expires_at`, `warning?`, `status` | человек, терминал не нужен |

Условие «человек»: `tty` указывает терминал (кроме отмеченных) и среди предков клиента (демон считает сам, не клиент) нет распознанного агента. Отказ: `human_required` с текстом «Это действие выполняет человек: откройте терминал сами…», запись в журнал `tool: cli` (`note` метод, `status: denied`, `initiator`, `pid`). Успех такого вызова тоже пишется (`status: ok`), кроме опроса `watch`, проверки адреса и письма с кодом. Лимит команд человека: 60 в минуту (`rate_limited`); ввод пароля и проверка адреса используют лимиты окна. Прочие коды: `locked_required` (смена сервера при разблокированном хранилище), `invalid_credentials`, `no_pending_unlock`, `twofactor_unsupported`, `new_device`, `bad_transfer` (формат, версия, срок или чужой сервер в переданной сессии), `invalid_field`.

Новые коды для агента (метод `resolve`): `locked_headless` (хранилище заблокировано, экрана нет) и `approval_headless` (запрос ждёт, а `watch` не запущен и окна нет). Метод `open_window` на машине без экрана отвечает `headless`.

Настройка `headless` (`auto`, `true`, `false`) есть в `GET /api/settings` (`settings.headless`) и принимается в `PUT /api/settings`; `GET /api/status` содержит `mode: {headless, setting}`.
