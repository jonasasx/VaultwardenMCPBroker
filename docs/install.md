# Установка брокера

Один файл `vaultwarden-mcp-broker.exe`. Двойной щелчок без аргументов запускает мастер: он ставит программу для текущего пользователя, без прав администратора. Код — `crates/installer`, команды — `crates/broker/src/install_cmd.rs`.

## Что делает установщик

1. Копирует себя в `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker\vaultwarden-mcp-broker.exe`. Запущенный из этого каталога файл не копируется. Установленная версия новее запущенной остаётся на месте.
2. Запускает демон из установленного файла (процесс без окна).
3. Автозапуск: значение `VaultwardenMcpBroker` в `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, команда `"<путь>\vaultwarden-mcp-broker.exe" daemon`.
4. Запись в «Установленных приложениях»: `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaultwarden-mcp-broker` (название, версия, `UninstallString` = `"<путь>" uninstall`).
5. Ярлык в меню «Пуск» текущего пользователя: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Vaultwarden MCP Broker.lnk`, цель — установленный `vaultwarden-mcp-broker.exe`, аргументы `open` (и `--data-dir`, если он задан), рабочий каталог — каталог программы, иконка из exe, подсказка «Окно управления Vaultwarden MCP Broker». Создаётся через COM (`IShellLink`, `IPersistFile`, модуль `crates/installer/src/shortcut.rs`), без внешних утилит. Повторный запуск сверяет цель, аргументы, каталог, иконку и подсказку и при расхождении (например, программа переехала) исправляет ярлык; дубликатов не плодит. Ярлык открывает окно управления и, если брокер не запущен, запускает его; запуск из меню «Пуск» идёт от `explorer.exe`, поэтому проверка «агент среди предков» его пропускает. Если окно открыть не удалось, причину показывает окно сообщения.
6. Подключает найденные агенты их официальными командами: `claude mcp add --scope user vaultwarden-mcp-broker -- <путь> mcp`, `codex mcp add vaultwarden-mcp-broker -- <путь> mcp`, `qwen mcp add --scope user vaultwarden-mcp-broker <путь> mcp`. Файлы настроек агентов установщик не правит, `claude mcp list` не вызывает. Нет агента — шаг пропускается со статусом.
7. Открывает окно управления в браузере. На машине без экрана (сессия 0, настройка `headless=true`; [cli.md](cli.md)) окно не открывается: установщик печатает следующий шаг: запустить `vaultwarden-mcp-broker unlock` в терминале, запросы смотреть `vaultwarden-mcp-broker watch`. `--no-open` по-прежнему отключает открытие.

Шаг «Запуск брокера» при перезапуске сообщает, что с хранилищем: «сохранённый ключ восстановлен без пароля» или «хранилище заблокировано: пароль нужно ввести в окне управления» (состояние спрашивается у установленного брокера командой `status`).

Повторный запуск проверяет каждый шаг и меняет только отличающееся: это обновление и починка. Настройки, ключ и решения не трогаются.

## Команды

| Команда | Действие |
|---|---|
| `vaultwarden-mcp-broker` | то же, что `setup` |
| `unlock`, `watch`, `approvals`, `approve`, `log`, `decisions`, `settings`, `status`, `lock`, `send`, `receive` | работа из терминала, в том числе на машине без экрана ([cli.md](cli.md)) |
| `setup [--no-open] [--no-agents] [--dry-run]` | установка или починка; `--dry-run` показывает план и ничего не меняет |
| `update --from <файл> (--sha256 <хэш> или --manifest <файл>) [--force] [--dry-run]` | заменить программу файлом: файл не запускается и не ставится, пока не проверен его SHA-256 (хэш из объявления о релизе или подписанный манифест, [releasing.md](releasing.md)); затем проверка командой `version`, перезапуск демона; более старую версию — только с `--force` |
| `uninstall [--purge] [--dry-run] [--quiet]` | удаление; без `--purge` данные остаются |
| `agents status` | как подключены агенты (читает настройки) |
| `agents connect\|disconnect <claude-code\|codex\|qwen-code\|all>` | подключить или отключить агента; отключается только запись `vaultwarden-mcp-broker` |
| `agents wrap [<агент:сервер>]`, `agents unwrap <агент:сервер\|all>` | обёртка чужих MCP-серверов (Playwright и др.); без аргумента — список; по умолчанию выключена |

При запуске без консоли (двойной щелчок, «Установленные приложения») итог показывает окно сообщения; из терминала — текст в терминале.

## Куда пишет

| Место | Что |
|---|---|
| `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker\` | программа |
| `%LOCALAPPDATA%\vaultwarden-mcp-broker\` | данные: настройки, решения «всегда», журнал, сохранённый ключ (под защитой Windows), `wrap-backups.json` |
| `HKCU\...\Run`, `HKCU\...\Uninstall\vaultwarden-mcp-broker` | автозапуск, запись удаления |
| `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Vaultwarden MCP Broker.lnk` | ярлык в меню «Пуск» |
| настройки агентов | только через их команды `mcp add` и `mcp remove` |

## Как удалить

«Параметры → Приложения → Установленные приложения → Vaultwarden MCP Broker → Удалить», либо `vaultwarden-mcp-broker uninstall`. Удаление сначала возвращает исходные записи обёрнутых серверов, снимает запись `vaultwarden-mcp-broker` у агентов, останавливает демон, убирает автозапуск, запись удаления и ярлык в меню «Пуск», удаляет файлы (после завершения самой программы, через несколько секунд). Данные и сохранённый ключ остаются; `uninstall --purge` стирает и их.

## Отключить агента, не удаляя брокера

`vaultwarden-mcp-broker agents disconnect claude-code` или кнопка «Отключить» в окне. Вернуть обёрнутый сервер — `agents unwrap <агент:сервер>`.

## Переменные для тестов и переносимых установок

Эти переменные (тесты, переносимая установка) читает только отладочная сборка (feature `dev-env`); релиз их игнорирует: `VW_MCP_BROKER_INSTALL_DIR` (каталог программы), `VW_MCP_BROKER_DATA_DIR`, `VW_MCP_BROKER_REGISTRY_ROOT` (вместо `Software`; тесты используют `Software\vaultwarden-mcp-broker-test\…`), `VW_MCP_BROKER_HOME` (профиль, где читаются настройки агентов), `VW_MCP_BROKER_SESSION` (`screen` или `headless`: есть ли экран), `VW_MCP_BROKER_SSH` (программа вместо `ssh` у `send`), `VW_MCP_BROKER_ASSUME_TTY` (стандартные потоки считаются терминалом), `VW_MCP_BROKER_CLI_PATH` (каталоги с программами агентов через `;`, заменяет `PATH`), `VW_MCP_BROKER_START_MENU_DIR` (папка меню «Пуск» с ярлыком; если задана одна из переменных `INSTALL_DIR`, `HOME`, `REGISTRY_ROOT`, а эта нет, ярлык кладётся в `<каталог программы>\.start-menu`, настоящее меню не затрагивается).

## Проверка

`cargo test --workspace` (нужны собранные примеры: `fakecli` из `crates/installer/examples` изображает CLI агентов и записывает вызовы). Тесты пишут только во временный каталог (в том числе ярлык — в свою папку «меню Пуск») и в `HKCU\Software\vaultwarden-mcp-broker-test`.
