# Management window: unified glossary

The window speaks to users without technical background. One concept has one word everywhere: on screens, in daemon responses, in the activity log and in the guide. This is checked by `src/lib/texts.test.ts` and by the e2e tests (`expectVocabulary` in `ui/e2e/helpers.ts`).

The interface comes in ten languages ([i18n.md](i18n.md)); English is the source. This glossary gives the English term first, the Russian term next to it, and how the term is used. The terms of the other eight languages are in the glossary of [i18n.md](i18n.md).

| Concept | English term in the interface | Russian term | Not used (English / Russian) |
|---|---|---|---|
| The password used to sign in to Vaultwarden | **vault password** | пароль от хранилища | master password / мастер-пароль |
| The service that stores passwords | **vault** | хранилище | "server" (except for the address) / сервер |
| The AI assistant | **agent** | агент | client, MCP client, bot / клиент, MCP-клиент, бот |
| A row in the vault | **item** | запись | secret, element / секрет, элемент |
| A value taken from an item | **password from the vault** ("password", "login", "one-time code" when it matters what is taken) | пароль из хранилища | placeholder, secret (in user-facing text) / плейсхолдер, секрет |
| Sign-in stored on disk | **saved sign-in** (in text about the period: "remembers an encrypted access key") | сохранённый вход | key, KDF, token / ключ, KDF, токен |
| How long the password stays remembered | **password retention period**, "How long not to ask for the password on this computer" | срок хранения пароля | TTL, session / сессия |
| Answer to a request | **Allow once**, **Deny**, **Always allow** | Разрешить один раз, Запретить, Разрешать всегда | Allow or Deny alone, Yes / No / Разрешить, Отклонить, Да / Нет |
| Stopping access | **Lock now** (a single action, no "Sign out of the vault") | Заблокировать сейчас | sign out, logout / выйти |
| Opening the window | **The window is out of date**, "open Vaultwarden MCP Broker from the Start menu" | Окно устарело | terminal, command, `vaultwarden-mcp-broker open` / терминал, команда |
| The agent's browser tools | **agent's browser** | браузер агента | Playwright, MCP |
| Updating the program | **update**, **version**, "Check now", "Update now", "Install automatically", "Only notify", "Do not check" | обновление, версия, Проверить сейчас, Обновить сейчас, Ставить автоматически, Только сообщать, Не проверять | patch, release, manifest, signature key / патч, релиз, манифест |
| Agents get passwords without a question | **unattended mode** ("Turn on unattended mode", "Turn questions back on"); the values taken are "secrets" only here | режим без присмотра | automatic mode, auto-approve / автоматический режим |
| Weakened protection | label **Protection weakened** | Защита ослаблена | unsafe mode / небезопасный режим |
| The section with commands and technical details | **For advanced users** (`<details data-expert>`, component `ExpertBlock`) | Для опытных | n/a |
| The page that lists who used which item | **Activity log** (navigation label and page title) | Журнал | audit trail, journal (in the window) |

The terminal commands of `vaultwarden-mcp-broker` ([cli.md](cli.md)) use the same words: "vault password", "vault", "agent", "item", "Allow once" (key `o`), "Always allow" (key `a`), "Deny" (key `d`), "Skip" (key `s`), "Lock now", "Protection weakened". Other languages have their own letters for the keys; the English ones keep working. Headless mode: "this machine has no screen" (the exact wording is in `crates/i18n/locales/en/`). The word "terminal" is required there, because the terminal is the only way to control the broker; in the window it still does not appear, except in the "For advanced users" block.

The words "master password", "MCP", "Playwright", "KDF", "terminal" and "key" (except the verbatim retention-period label) are not shown anywhere except in the "For advanced users" block (`<details data-expert>`, component `ExpertBlock`): it holds commands, the window address and technical details. The block is collapsed by default. In the documentation the technical terms are used freely; the restriction applies to the interface text.

## Form

- Dates: "19 December 2026" in English, "19 декабря 2026" in Russian; time "18:10" (24-hour clock). The month is written as a word. The formats of the other languages follow `Intl`.
- Errors: say what happened and what to do, without codes or jargon. If the user cannot help themselves (internal error, no connection), put a "Copy details for support" button under the text.
- Buttons: a verb ("Allow once", "Sign in to the vault", "Go to the home page").
- Auxiliary text is not smaller than 14 px; touch targets on a narrow screen are not smaller than 44 px.
