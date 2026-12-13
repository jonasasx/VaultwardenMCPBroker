# Management window: unified glossary

The window speaks to users without technical background. One concept has one word everywhere: on screens, in daemon responses, in the log and in the guide. This is checked by `src/lib/texts.test.ts` and by the e2e tests (`expectVocabulary` in `ui/e2e/helpers.ts`).

The interface is currently in Russian and will be localized in a separate step. This glossary is bilingual: it gives the Russian term shown in the interface, its English equivalent for documentation and for the future English interface, and how the term is used.

| Concept | Russian term in the interface | English equivalent | Not used (Russian / English) |
|---|---|---|---|
| The password used to sign in to Vaultwarden | **пароль от хранилища** | vault password (the Vaultwarden master password) | мастер-пароль, master password |
| The service that stores passwords | **хранилище** | vault | сервер (except for the address) / "server" |
| The AI assistant | **агент** | agent | клиент, MCP-клиент, бот / client, MCP client, bot |
| A row in the vault | **запись** | item | item (English loan word), секрет, элемент / secret, element |
| A value taken from an item | **пароль из хранилища** (when it matters what is taken: «пароль», «логин», «одноразовый код») | password from the vault ("password", "login", "one-time code" when specific) | плейсхолдер, секрет / placeholder, secret (in user-facing text) |
| Sign-in stored on disk | **сохранённый вход** (in text about the period: «запоминает зашифрованный ключ доступа», verbatim from a UX review) | saved sign-in ("remembers an encrypted access key") | ключ, KDF, токен / key, KDF, token |
| How long the password stays remembered | **срок хранения пароля**, «Как долго не спрашивать пароль на этом компьютере» | password retention period ("How long not to ask for the password on this computer") | TTL, сессия / session |
| Answer to a request | **Разрешить один раз**, **Запретить**, **Разрешать всегда** | Allow once, Deny, Always allow | Allow, Deny (untranslated) |
| Stopping access | **Заблокировать сейчас** (a single action, no «Выйти из хранилища») | Lock now (no "Sign out of the vault") | выйти, logout |
| Opening the window | **Окно устарело**, «откройте «Vaultwarden MCP Broker» из меню «Пуск»» | The window is out of date; "open Vaultwarden MCP Broker from the Start menu" | терминал, команда, `vaultwarden-mcp-broker open` / terminal, command |
| The agent's browser tools | **браузер агента** | agent's browser | Playwright, MCP |
| Updating the program | **обновление**, **версия**, «Проверить сейчас», «Обновить сейчас», «Ставить автоматически», «Только сообщать», «Не проверять» | update, version, Check now, Update now, Install automatically, Only notify, Do not check | апдейт, релиз, патч, манифест, подпись ключом / update (loan word), release, patch, manifest |
| Weakened protection | label **Защита ослаблена** | Protection weakened | небезопасный режим / unsafe mode |
| The section with commands and technical details | **Для опытных** (`<details data-expert>`, component `ExpertBlock`) | For advanced users | n/a |

The terminal commands of `vaultwarden-mcp-broker` ([cli.md](cli.md)) use the same words: «пароль от хранилища» (vault password), «хранилище» (vault), «агент» (agent), «запись» (item), «Разрешить один раз» (Allow once, key `о`), «Разрешать всегда» (Always allow, key `в`), «Запретить» (Deny, key `з`), «Заблокировать сейчас» (Lock now), «Защита ослаблена» (Protection weakened). Headless mode: «на этой машине нет экрана для окна» ("this machine has no screen for the window"). The word «терминал» (terminal) is required there, because the terminal is the only way to control the broker; in the window it still does not appear, except in the «Для опытных» (For advanced users) block.

The words «мастер-пароль» (master password), «MCP», «Playwright», «KDF», «терминал» (terminal) and «ключ» (key, except the verbatim retention-period label) are not shown anywhere except in the «Для опытных» block (`<details data-expert>`, component `ExpertBlock`): it holds commands, the window address and technical details. The block is collapsed by default. In English documentation the technical terms are of course used freely; the restriction applies to the interface text.

## Form

- Dates: «19 декабря 2026» (19 December 2026), time «18:10». The month is written as a word, without «г.». In an English interface use "19 December 2026" and a 24-hour clock.
- Errors: say what happened and what to do, without codes or jargon. If the user cannot help themselves (internal error, no connection), put a «Скопировать сведения для поддержки» ("Copy details for support") button under the text.
- Buttons: a verb («Разрешить один раз» "Allow once", «Войти в хранилище» "Sign in to the vault", «Перейти на главную» "Go to the home page").
- Auxiliary text is not smaller than 14 px; touch targets on a narrow screen are not smaller than 44 px.
