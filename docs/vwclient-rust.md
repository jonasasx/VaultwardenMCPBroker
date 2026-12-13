# crates/vwclient: клиент протокола Vaultwarden на Rust

Клиент без `bw`; поведение описано в [vwclient.md](vwclient.md). Проверен на Vaultwarden 1.37.5. Крейт `forbid(unsafe_code)`, `unwrap`/`expect` в библиотеке запрещены lint'ом.

## Что поддержано

Prelogin; KDF PBKDF2-SHA256 и Argon2id с границами Bitwarden; `connect/token` (password, refresh, повтор после 401, `client_credentials`); 2FA authenticator и e-mail через `TwoFactorPrompt` (до 3 попыток, `send_email()`); EncString типов 0, 2, 4; ключи записей; организации; ленивая расшифровка (`find_exact`, `find_one`, `resolve`, `resolve_name`); TOTP RFC 6238; `lock` с затиранием; `export_session`/`unlock_from_session`; типизированные ошибки (`thiserror`) без значений, имён записей и тел ответов; настраиваемые URL, таймаут, корневой сертификат; `http://` только для loopback; редиректы не выполняются; лимит размера ответа.

Не поддержано: WebAuthn, Duo, YubiKey, U2F; подтверждение нового устройства (`Error::NewDeviceVerification`); Send, вложения, политики, запись записей; карты, личности, SSH-ключи; EncString 1, 3, 5, 6; Steam TOTP; XChaCha20/COSE; SSO.

## Особенности реализации

- Асинхронный API (tokio). `unlock`, `unlock_from_session`, `sync` — `async`; `lock`, `find_*`, `resolve*`, `export_session`, `stats` синхронные. Отмена — сброс future, `context.Context` нет; таймаут — `Config::timeout` или `tokio::time::timeout`.
- KDF считается в `spawn_blocking` (рантайм не блокируется); пароль на время расчёта копируется в затираемый буфер.
- Затираются: `Secret` (`Zeroizing<Vec<u8>>`, `Debug`/`Display`/`Serialize` дают `[REDACTED]`), ключ пользователя и организаций, токены, секрет API-ключа, мастер-ключ, хэш пароля, тело запроса токена и заголовок `Authorization` (`Bytes::from_owner` затирает буфер при последнем освобождении), тело ответа (читается потоком в заранее выделенный затираемый буфер, лимит размера проверяется по ходу чтения), сессия `export_session`, ключ RSA (`rsa` затирает при drop), состояние HMAC/SHA/AES.
- Не затираются: буферы hyper/rustls/h2 внутри reqwest (копии токена в сетевых буферах), промежуточные `String` внутри `serde_json` при разборе (шифртекст и токены в `Zeroizing<String>`, остальное — шифртекст), ввод `rpassword` в живом тесте. Расшифрованные значения записей в общих структурах не живут.
- MAC сравнивается через `hmac::verify_slice` (постоянное время). RSA-расшифровка с блайндингом от ОС.
- `Config::new(url)` вместо литерала структуры; `Credentials::new(..).with_api_key(..).with_two_factor(..)`. `Config.HTTPClient` нет: свой клиент не подставить. Прокси берутся из окружения/системы.
- `ItemRef::hosts()` разбирает URI вручную: порт сохраняется, как написан.
- Добавлено: `ServerErrorKind::TooLarge/Transport/Status/Malformed`, `Error::Prompt` (ошибка колбэка 2FA с причиной), отмена `unlock` при параллельном `lock` (результат отбрасывается и затирается), обработка `null` в `fields`/`uris`.

## Формат сессии

Версия 1. JSON, байты в base64; поля `version`, `identity_url`, `api_url`, `email`, `kdf`, `device_id`, `user_key`, `private_key`, `refresh_token`, `client_id`, `client_secret`, `exported_at` (RFC 3339 UTC). Ключ пользователя лежит открытым: хранить под защитой ОС. `exported_at` при чтении не проверяется. Поведение отказов: `BadSession` без обращения к серверу, `AuthFailed` при отказе сервера, `Server` при недоступности.

## Зависимости

| Крейт | Зачем |
|---|---|
| `zeroize` (serde), `subtle` | затирание; сравнение в постоянном времени |
| `aes`, `cbc`, `hmac`, `sha1`, `sha2`, `pbkdf2`, `argon2`, `hkdf`, `rsa` | RustCrypto: AES-CBC, HMAC-SHA256, TOTP (SHA1/256/512), PBKDF2, Argon2id, HKDF-Expand, RSA-OAEP SHA-1 (ключи организаций) |
| `reqwest` (rustls, http2, system-proxy), `tokio` (sync, time, rt) | HTTP без OpenSSL; корни ОС через platform verifier; провайдер crypto rustls — aws-lc-rs |
| `serde`, `serde_json`, `base64` (без simd-unsafe), `bytes`, `getrandom`, `thiserror` | разбор, кодирование, затираемые буферы запросов, UUID устройства, ошибки |

Разработка: `rcgen`, `rustls`, `tokio-rustls` (TLS-сервер с корневым сертификатом, ключи создаются при прогоне), `rpassword` (скрытый ввод), `getrandom/sys_rng` (RSA в testkit). `cargo tree -d -e normal`: единственный дубль `windows-link` (0.2 и 0.101, транзитивно). С dev: ещё `getrandom` 0.2 (через `ring` у `rcgen`). `cargo audit` (1641 advisory, 233 крейта): уязвимостей нет. `cargo deny` не ставился.

## Тесты

`cargo test -p vwclient` — 37 тестов в процессе: векторы (официальные Bitwarden SDK, RFC 5869, RFC 6238, независимые), фальшивый сервер (2FA, refresh, 401, API-ключ, враждебный сервер, редиректы, лимит ответа, затирание при `lock`, гонки `lock` с `sync` и восстановлением, отмена future, таймаут), TLS с корневым сертификатом.

Настоящий Vaultwarden: `VWCLIENT_TEST_URL=http://127.0.0.1:<порт>` включает три интеграционных теста (PBKDF2 и Argon2id; 2FA и API-ключ; экспорт и восстановление сессии).

Стенд: временный контейнер `vaultwarden/server:1.37.5`, `SIGNUPS_ALLOWED=true`, `LOGIN_RATELIMIT_SECONDS=1`, `LOGIN_RATELIMIT_MAX_BURST=255`. Максимум 255 (тип `u8`): значение 100000 Vaultwarden отбрасывает и берёт 10. Полный прогон расходует около 120 запросов лимитера, пополнение 1 в секунду; после 429 подождать несколько минут или пересоздать pod.

Живой тест (скрытый ввод пароля и кода 2FA, читает только `spike-broker-test`, печатает длины): `cargo test -p vwclient --features live --test live -- --nocapture` с `VW_URL` и `VW_EMAIL`.

## Замеры

i7-10510U (без SHA-NI), release (`opt-level 3`, LTO), `cargo test --release -p vwclient --lib -- --ignored --nocapture bench_`:

| | Время |
|---|---|
| KDF PBKDF2 600 000 + хэш + Unlock-расшифровка | 0,86–1,3 с |
| Argon2id 64 МиБ / 3 / 4 | 0,23–0,25 с |
| `resolve` по ссылке (1000 записей) | 11 мкс |
| `resolve_name`, 1000 записей | 6,3 мс |
| TOTP | 3 мкс |

Крейт `argon2` собран без `parallel`: включение тянет `rayon`, не включено. Против настоящего Vaultwarden (debug-сборка с оптимизацией): `sync` 90–230 мс, 13 `resolve_name` 5–20 мс, `unlock_from_session` 110 мс.

Размер release-бинарника: тестовый `live` (harness, `lto`, `strip`, `panic=abort`, reqwest+rustls+aws-lc-rs) — 5,8 МБ.
