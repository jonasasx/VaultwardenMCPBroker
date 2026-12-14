# Management window: the interface (`ui/`)

The daemon's local page: connecting the vault, unlocking, agent requests, the audit trail, permissions, settings. React 19, Vite, TypeScript `strict`, Tailwind v4 and a small set of UI components (`src/components/ui`, `StateViews`, `ThemeToggle`, `PageContainer`, `index.css`, `public/theme-init.js`, `e2e/kit.spec.ts`). The set is built on Base UI (`@base-ui/react`), `class-variance-authority`, Tailwind CSS and `lucide-react` icons. The API contract is in [daemon-api.md](daemon-api.md).

The window comes in ten languages ([i18n.md](i18n.md)); the texts are in dictionaries (`ui/src/i18n/messages/<language>/*.ts`), English is the source. The texts quoted below are the English ones.

## Structure

| Path | What |
|---|---|
| `src/pages` | `HomePage` (agent requests, the state in one line, recent actions), `WizardPage` (2 steps: the "vault and password" form, then agents and a check), `JournalPage` (the activity log: date presets, filters, search, CSV), `PermissionsPage`, `SettingsPage`, `KitPage` (component showcase, `/kit`) |
| `src/components` | `UnlockForm` (password, retention period, 2FA code; in `connect` mode also the address and email, with an address check), `ApprovalCard`, `StatusCard`, `GlobalBanners` (window opened by an agent, modified files, "agent is waiting", the live region), `RiskDialog` (turning a protection off with a code from the window), `AgentsPanel`, `WrapPanel`, `SessionProblem`, `ErrorNotice` (the "Copy details for support" button), `ExpertBlock`, `Hint`, `RadioGroup`, `ConfirmDialog`, `SiteHeader` |
| `src/lib` | `api.ts` (axios, errors, the in-memory session), `session.ts` (the token from the address), `StatusContext.tsx` (polling every 3 s, signals about new requests), `unlockFlow.ts`, `format.ts`, `texts.ts`, `notify.ts` (sound, browser notification, a dot on the icon), `locked.ts` ("the agent stopped"), `support.ts` |
| `src/project.css` | project fixes on top of the kit (field borders, focus, touch targets, the select list); the kit itself is unchanged |
| `mock/server.mjs` | a mock daemon that follows the contract |
| `e2e`, `e2e/real` | Playwright against the mock and against a real daemon |

## Build

```text
cd ui && npm ci && npm run build          # ui/dist
cargo build --release                      # build.rs embeds ui/dist into the daemon
```

Without Node: `cargo build` without `ui/dist` produces a daemon with a placeholder from `crates/daemon/web` (an unlock form and a request list). Before a release, `ui/dist` must be built, otherwise the binary keeps the placeholder (`crates/daemon/src/assets.rs`: `has_bundle()`). Development: `VW_MCP_BROKER_UI_DIR=<path>/ui/dist` makes the daemon read files from disk, so there is no need to rebuild the daemon (this switch exists only in a debug build). UI routes (`/log`, `/settings`, ...) return `index.html`; a request for a file with an extension that does not exist returns 404. The daemon's CSP forbids inline styles, so `main.tsx` wraps the app in `CSPProvider disableStyleElements` (otherwise Base UI inserts a `<style>`).

## Window session

The token from the address (`#token=…`, valid 30 seconds, single use) is exchanged for a session: `POST /api/session` returns it in the response body. The page keeps the value **only in a module variable** (`api.ts`) and sends it in the `X-Broker-Session` header. There are no cookies, `localStorage` and `sessionStorage` are not used, and the value is not in the address (checked by the vitest test `api.test.ts` and the e2e test `states.spec.ts`). Consequences: reloading the page or closing the tab loses the session, and the window shows "The window is out of date" with the text "Close the window and open "Vaultwarden MCP Broker" from the Start menu."; the command `vaultwarden-mcp-broker open` appears only in the "For advanced users" block. Navigation inside the window is done by the router without a reload, so tests use `spaGo` instead of `page.goto`. The price of this decision: you cannot refresh the page (F5). That is a deliberate security choice.

## Agent requests (the card)

The card shows: the heading "<agent> asks to send a request to <address> with your password "<item>"" (the verb depends on the action: send a request, run a command, write a file, call a tool) and a "What exactly" block (the request method and address; the command or tool call; the file path and the start of the content; monospaced, up to 96 px high with scrolling and keyboard focus). It also shows yellow notices (the agent is not verified by the daemon or named itself differently; the request address does not match the item's address), a 5-minute countdown (the last 30 seconds in red), two equal answers "Allow once" and "Deny", and under them a quiet button "Always allow for <address>". "Always allow" is absent if `always_allowed: false` (a command, a file, a tool), if the agent is not verified or if the address does not match. After an answer, focus moves to the next request or to the list heading. New requests are announced to screen readers (`aria-live="assertive"`), change the tab title to `(N)` and the icon (a red dot), and on other pages a banner appears at the top: "An agent is waiting for your answer: N requests".

## Signal outside the tab

- When the window is closed, the Windows notification is shown by the daemon itself (a `Shell_NotifyIconW` balloon, the text "An agent is waiting for your answer"; clicking it opens the window; see [daemon.md](daemon.md)).
- When the tab is open but not in view: a sound (two tones, WebAudio), the `Notification API` and a dot on the icon. They are set on the "Settings" page, "Signal for new requests" (`localStorage`, key `sb-signals`: two flags, not a secret). The browser may refuse to play sound until the page has received a click; this is normal.
- A native WinRT notification (Toast) with AppUserModelID registration is not implemented. Estimate: 1-2 days (a Start menu shortcut with an AUMID, a COM activator for the click, handling of the wait). The gain is that the notification stays in the Notification Center and is more reliable under Focus Assist. The balloon works without registration.

## Texts

Texts that depend on data (agent and field names, block reasons, retention periods, decisions, audit events) live in `src/lib/texts.ts` and `src/lib/format.ts`. The rest sits next to its screen. Error messages are taken from the API response (`error.message`); the window has its own only for a lost connection (`api.ts`) and for field checks before sending (`settingsForm.ts`, `unlockFlow.ts`). The single vocabulary is [ui-glossary.md](ui-glossary.md): "vault password", "agent", "item", "password from the vault" (the other languages follow the glossary in [i18n.md](i18n.md)). The words "master password", "MCP", "Playwright", "KDF", "terminal" and "key" are not shown outside the "For advanced users" block (`ExpertBlock`, `<details data-expert>`); the only exception is the label of the password retention period. Errors follow the rule "what happened and what to do". Errors with no clear next step get the "Copy details for support" button (version, time, code, request, message; no passwords and no request bodies).

## Mock and tests

- `npm run mock` starts a mock on `127.0.0.1:4780`; sign in at `http://127.0.0.1:4780/#token=good-token`, password `correct-horse`, 2FA code `123456`. `npm run dev` proxies `/api` to the mock.
- A scenario is set by `POST /__mock/reset` with a body made of the fields of `defaults()` in `mock/server.mjs`: `locked`, `lock_reason`, `configured`, `twofactor: {providers, code}`, `capabilities`, `audit`, `auditCount`, `decisions`, `policy`, `delays: {path: ms}`, `failNext: [{path, method, status, code, message, field, headers, drop}]`. Other endpoints: `POST /__mock/approval` (an agent request), `/__mock/expire` (401 on every call), `GET /__mock/state` (all calls with bodies).
- Scenario fields of the mock beyond those listed: `hub` (the state of Agent Hub: `manual`, `stale`, `foreign`, `connected`, `not_installed`), `windowOpenedByAgent` (an agent id), `tamperNotice`, `sessionStale`, `lockedRefusals`, `settings`, `policy.default_server`, `confirmCodeValue`; the addresses `down`/`offline` and `weird`/`unknown` in `POST /api/server/check` produce "not responding" and "does not look like a vault". The mock accepts the session only in the `X-Broker-Session` header.
- `npm run lint` (eslint and `tsc --noEmit`), `npm test` (vitest), `npm run e2e` (build plus Playwright against the mock, projects `light` and `dark`, screenshots in `e2e/screenshots`), `npm run e2e:real` (a real daemon).
- The UX review rules are implemented as tests (`e2e/ux.spec.ts`, both themes, 360 and 1280 px): no forbidden words outside "For advanced users"; a single `h1`; every `role="radio"` has `aria-checked` and the arrow keys switch it; buttons, fields, links and switches are at least 44 px at 360 px; the contrast of field and switch borders is at least 3:1; no horizontal scrolling; axe (AA) on all screens. Screenshots (`e2e/screenshots.spec.ts`, 37 states, 4 sets) are taken as they are; horizontal scrolling in any of them fails the test and names the element.
- `e2e:real` builds and runs `crates/daemon/examples/dev_stack.rs` (feature `testkit`): a daemon on a temporary directory, a fake Vaultwarden with 2FA, and a control server that plays the agent (`POST /resolve` waits for an answer in the window). The interface comes from the embedded build. Variables: `CARGO_TARGET_DIR`, `VW_MCP_BROKER_TMP` (temporary files), `DEV_STACK_APPROVAL_TIMEOUT` (seconds, 15). The stand's daemon accepts the agent from the client's hint (`claude-code`): cards from the client `claude-code` are verified, other names get a yellow notice; `--no-agent` removes the hint. The test's calls to the API take the session from the page's own headers.
- `crates/daemon/examples/fake_vault.rs` (`cargo run -p daemon --example fake_vault --features testkit -- [--port N] [--no-2fa]`): only a fake Vaultwarden on 127.0.0.1, one JSON line (`url`, `email`, `password`, `twofactor`, `items` without values), running until the end of stdin or a `quit` line. It lets you unlock an installed daemon with fictitious data (`POST /api/unlock`; http is allowed for loopback).

## Connecting agents

Step 3 of the wizard and the "Agents" section in settings work through `crates/daemon` (`integrations.rs`, `http_integrations.rs`): the `capabilities.clients` flag in `/api/status`, `GET /api/clients` (`id`, `name`, `installed`, `connected`, `version`, `reason`, `state`, `manual`), `POST /api/clients/{id}/connect|disconnect` (`result`, `message`, `client`). The section "Protect password entry in the agent's browser" in settings is `GET/POST /api/wrap`, visible when `capabilities.wrap` is set; the commands for launching tools are moved into "For advanced users". Agent statuses: "Connected", "Found, not connected" (with a "Connect" button), "Connection needs repair", "Not found", "Manual step needed" (only Agent Hub, which a person must confirm in the hub itself: no connect or disconnect button, the reason text says what to do, a "Copy configuration" button copies the ready entry for this machine, the entry itself being in "For advanced users"; see [agent-hub.md](agent-hub.md)). Agent Hub is also "Not found" or, when the hub's registry lists the broker, "Connected" with the note that the connection is removed in the hub itself. After connecting, the daemon's message tells the user to restart the agent. Without the `clients` flag the page shows the agents found (`agents` from the status) with the status "Found, restart the agent" (Agent Hub: "Manual step needed"), with no "coming soon" and no errors. The wizard's "Agents" step ends with a "Check that everything works" block and a "Go to the home page" button. The list of `vaultwarden-mcp-broker mcp` processes is now `GET /api/connections`; the interface does not use it.

## Turning a protection off and changing the address

The "Updates" section in settings (`UpdatesPanel`, `src/lib/updates.ts`) is shown when `capabilities.updates` is set. It reads `GET /api/update`: the installed version, a status line (`unchecked`, `up_to_date`, `available`, `applying`, `error`), the notes of the new version, the result of the last update (`last_apply`: updated, or the previous version restored), the radio group "How to update" (`update_policy`: "Install automatically", "Only notify", "Do not check"; saved with `PUT /api/settings`), the buttons "Check now" (`POST /api/update/check`) and "Update now" (`POST /api/update/apply`). `blocked: approvals_pending` disables the update button and shows `blocked_text`; `blocked: consent_required` (the password is kept in the broker's memory only) opens the dialog "The vault will lock" and the request goes with `allow_lock: true`. While the update runs, the panel polls every 2 seconds and ignores the dropped connection (the broker restarts); it finishes when `last_apply` with a time after the click appears. On the home page a banner "Version … is out." with a link to settings shows when a version is available and the policy is "Only notify" or the update is mandatory (`forced`). The mock takes the scenario field `update` (`state`, `latest`, `forced`, `notes`, `error`, `lastApply`, `onCheck`: a partial answer for "Check now", `checkFails`, `applyMs`, `applyOutcome`: `applied` or `rolled_back`) and `settings.update_policy`.

**Unattended mode.** While `status.approval.mode` is `allow_all`, `GlobalBanners` shows a banner on every page (`data-testid="unattended-banner"`: the text, the end or "Until you turn it off.", the button "Turn questions back on", which sends `approval_mode: "ask"` without a code). The Settings page has a card "Unattended mode" (`unattended-card`): the state, the risk text, the choice of the duration (1 hour, 24 hours, 7 days, until I turn it off) and the button that opens `RiskDialog` with the kind `approval_mode`; the confirmation sends `approval_mode: "allow_all"`, `allow_all_for` and `confirm_code`. The mock keeps the mode in `settings.approval_mode` and `settings.allow_all_until` (a scenario may set both) and closes a timed mode whose end passed.

The switches "Ask on first use of an item" and "Bind to the address of the item", when turned off, open `RiskDialog`: the window asks the daemon for a one-time code (`POST /api/settings/confirm`), shows it in large type and waits until the person types it back; the "Turn off anyway" button is enabled only when they match, and `confirm_code` goes into `PUT /api/settings`. A stale or wrong code: the dialog requests a new one and says so. If the window was opened by an agent, or the session is older than 10 minutes, the daemon refuses to issue the code; the dialog shows its text ("… Close the window and open it again: …") and does not allow confirmation. With `window_opened_by_agent` the switches are disabled, and a red banner with a "Lock now" button appears at the top. While a protection is weakened, the home page shows the "Protection weakened" label with a list and a link to settings (`status.protection`). Changing the vault address (in settings while locked, and in the wizard) requires the dialog "Your password will be sent to a different address" (`confirm_server_change`).

## Notes on the component kit

The components were not changed. Project rules are in `src/project.css`, and each can be moved into the kit:

1. Field and switch border: the `--input` token of the light (`#d4dae0` on white, 1.4:1) and dark (`#30363d`, 1.6:1) themes fails 3:1 (WCAG 1.4.11). Proposal: a separate `--control-border` token (`#7a838d` and `#6e7681`) for `Input`, `SelectTrigger`, `Switch`, `Textarea`.
2. Focus: the `ring-ring/50` ring is semi-transparent. Proposal: `:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px }`, with `--focus-ring` `#0b6a73` and `#4dc9d4`.
3. Touch targets: `Button` is 24-36 px, `Input` and `Select` 36 px, the dialog close button 28 px. Proposal: `min-height: 44px` for them at widths up to 639 px.
4. The select list grows to the longest label and overflows the edge at 360 px; proposal: `max-width: calc(100vw - 2rem)` and line wrapping in `SelectItem`.
5. `ThemeToggle`: 24 px buttons, no `aria-pressed`.

## Deferred

- A default auto-lock of 8 hours: this changes a daemon default and needs a decision.
- Self-service password reset: the vault administrator does the reset, and the window only explains it.
- "CSV" exports only the loaded part of the audit trail (up to 1000 entries).

## Notes

- `engines.node` is `>=22`.
- There is no separate server and no `Dockerfile`: the daemon serves the page; sign-in uses the daemon's one-time token. A 401 shows the "The window is out of date" screen instead of redirecting to a login.
- Checks: `eslint` and `@axe-core/playwright` (AA contrast).
