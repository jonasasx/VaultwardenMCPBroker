# vwclient: клиент протокола Vaultwarden

Клиент Vaultwarden/Bitwarden без `bw`. Текст написан по первой реализации на Go, которая в репозиторий не входит: имена в скобках историчны, актуальный код — в [vwclient-rust.md](vwclient-rust.md). Проверен на Vaultwarden 1.37.5 (web-vault 2026.6.0).

## Что поддержано

- Вход: prelogin, KDF PBKDF2-SHA256 и Argon2id (границы параметров как в клиентах Bitwarden, сервер не может занизить стоимость), `connect/token` (grant `password`, scope `api offline_access`, параметры устройства), refresh по `refresh_token`, повтор после 401.
- Вход по персональному API-ключу (`client_credentials`, `user.<id>`) с разблокировкой мастер-паролем; 2FA в этом режиме не спрашивается.
- 2FA: authenticator (0) и e-mail (1) через обратный вызов `TwoFactorPrompt` (до 3 попыток кода); для e-mail `SendEmail` вызывает `/api/two-factor/send-email-login`. Остальные провайдеры дают `ErrTwoFactorRequired`. Remember-токен не запрашивается и не хранится.
- Расшифровка: EncString типов 0 и 2 (MAC в постоянном времени, до расшифровки), тип 4 (RSA-OAEP SHA-1) для ключей организаций, ключи записей (`key`), организационные записи. Имена и значения хранятся шифртекстом и расшифровываются по запросу: `FindExact` расшифровывает имена по одному и не удерживает их, `Resolve` — одно поле.
- API: `Unlock`, `Lock`, `Sync`, `FindExact`, `FindOne`, `Resolve`, `ResolveName`, `TOTP`, `ExportSession`, `UnlockFromSession`. Поля `Resolve`: `password`, `username`/`login`, `notes`, `uri`, `totp`, имя пользовательского поля; префикс `field:` для поля, названного как встроенное. Точное совпадение имени; удалённые записи не видны; одинаковые имена дают `ErrAmbiguous`.
- TOTP: RFC 6238, `otpauth://` и голый base32, SHA1/256/512, 6–8 цифр, любой период; сид разбирается из байтов.
- Ошибки: `ErrLocked`, `ErrNotSynced`, `ErrNotFound`, `ErrAmbiguous`, `ErrTwoFactorRequired`, `ErrAuthFailed`, `ErrServer`, `ErrDecrypt`, `ErrUnsupported`, `ErrBadSession`, `ErrNewDeviceVerification`. Тексты без имён записей, значений и тел ответов сервера. `Secret` печатается как `[REDACTED]` (fmt, JSON).
- Транспорт: настраиваемые URL, таймаут, свой корневой сертификат, `InsecureSkipVerify` (только тесты), `http://` только для loopback, редиректы не выполняются, лимит размера ответа.

## Чего нет

WebAuthn, Duo, YubiKey, U2F; подтверждение нового устройства по e-mail (возвращается `ErrNewDeviceVerification`, не проверено); Send; вложения; политики организаций; запись и изменение записей; карты, личности и SSH-ключи (читаются только `notes` и пользовательские поля); EncString типов 1, 3, 5, 6; Steam TOTP; XChaCha20/COSE; вход через SSO.

## Допущения протокола

- Соль KDF: нормализованный e-mail; если prelogin вернул `salt`, используется он. Соль Argon2id: SHA-256 от соли.
- Ключ пользователя берётся из `Key` ответа токена, затем из `UserDecryptionOptions.MasterPasswordUnlock`, затем из `/api/accounts/profile`.
- Ключи организаций расшифровываются при `Sync`; закрытый RSA-ключ существует только на время `Sync`. Записи организаций без ключа пропускаются (`SyncStats.Skipped`).
- Vaultwarden 1.37.5 не меняет refresh-токен при обновлении; другие серверы могут. `SessionDirty()` сообщает, что сохранённую копию сессии надо выгрузить заново.
- Ограничение Go: токены и ответы JSON проходят через `string` и буферы `encoding/json`, их затереть нельзя. Это шифртекст и токены доступа; ключ пользователя, мастер-ключ, значения полей и TOTP-сид держатся в `[]byte` и затираются.

## Формат сессии (`ExportSession`)

JSON, поле `version` = 1; поля с байтами — base64. Содержит ключ пользователя в открытом виде: хранить только под защитой ОС (DPAPI/Keychain) и затирать после использования. Мастер-пароля и мастер-ключа нет.

`version`, `identity_url`, `api_url`, `email`, `kdf` (`type`, `iterations`, `memory_mb`, `parallelism`; справочно), `device_id`, `user_key` (32 или 64 байта), `private_key` (EncString, как выдал сервер), `refresh_token`, `client_id` и `client_secret` (только вход по API-ключу), `exported_at`.

`UnlockFromSession` не запускает KDF. Адреса в состоянии должны совпасть с настроенными (refresh-токен не уходит на другой сервер), ключ проверяется расшифровкой `private_key`; затем всегда идёт обновление токена. Повреждённое состояние: `ErrBadSession`, без обращения к серверу. Отказ сервера (просроченный или отозванный refresh-токен, смена мастер-пароля, ротация API-ключа): `ErrAuthFailed`, всё затёрто. Недоступный сервер: `ErrServer`, всё затёрто, сохранённая копия остаётся годной.
