# Pitlane

[English](README.md) · **Українська**

Швидкий open-source лаунчер і контент-менеджер для **Assetto Corsa** під Windows.

> Не пов'язаний із Kunos Simulazioni, Steam / Valve, Custom Shaders Patch або авторами Content Manager.

## Можливості

- **Заїзд** — вибір автомобіля, скіна, траси й конфігурації, режими «Тренування» / «Гаряче коло» / «Гонка» / «Трек-дей» / «Дрифт», налаштування погоди, часу, температури та зчеплення траси, пресети допомоги водієві («Профі» / «Стандарт» / «Легко» / «Власні»), історія нещодавніх налаштувань, перегляд результатів сесії (`race_out.json`) і журналу помилок (`log.txt`).
- **Бібліотека** — швидка паралельна та інкрементальна індексація з мініатюрами, стійкий парсинг нестандартних `ui_*.json` із модів, ізоляція падінь окремих елементів, пошук, багатопараметричні фільтри, обране, власні теги, відкриття теки контенту та відстеження змін у реальному часі.
- **Безпечний менеджер модів** — встановлення перетягуванням або через діалог вибору файлів для `.zip`, `.7z`, `.rar` і тек із захистом від zip-slip, zip-бомб та виконуваних файлів, перегляд конфліктів («Замінити» / «Залишити» / «Пропустити»), автоматичні резервні копії замінених модів, увімкнення/вимкнення та видалення в Кошик. Оригінальний контент Kunos захищено від видалення.
- **Custom Shaders Patch (CSP)** — автоматичне визначення версії та збірки, автоматичне завантаження й встановлення в один клік із публічного каталогу `acstuff.club/patch/` (із прогресом у реальному часі та скасуванням) плюс локальне встановлення з `.zip` (коренева структура, тека-обгортка та JSGME), автоматичні знімки для відкату, відкат в один клік та увімкнення/вимкнення — без втручання в `Documents\Assetto Corsa\cfg\extension`.
- **Онлайн-браузер серверів** — офіційне лобі Kunos (з офлайн-кешем і підтримкою власної адреси лобі), додавання за IP, паралельний UDP-пінг, отримання актуальних даних через `/INFO`, `/JSON` і `/api/details`, перевірка відсутнього контенту й вимог CSP та пряме підключення через `[REMOTE]`.
- **Дані користувача та UX** — інтерфейс англійською та українською (`en` / `uk`), темна і світла теми, палітра команд `Ctrl+K`, експорт/імпорт резервної копії `user.db` у JSON, перевірка оновлень через GitHub Releases і повна відсутність потреби у правах адміністратора.

## Гарантії безпеки

- **Ніколи не запускається від імені адміністратора** (включно з користувацьким NSIS-інсталятором).
- **Ніколи не видаляє файли назавжди** — видалені моди потрапляють до Кошика Windows, а замінені файли, моди й версії CSP автоматично зберігаються в `%APPDATA%\Pitlane\backups`.
- **Файли гри залишаються єдиним джерелом істини** — `%LOCALAPPDATA%\Pitlane` містить лише тимчасові кеші (`index.db`, `thumbs`, `tmp`, `lobby_cache.json`).

## Встановлення

Завантажте останній інсталятор для Windows (`Pitlane_*_x64-setup.exe` або `.msi`) зі сторінки GitHub Releases і перевірте контрольну суму за `SHA256SUMS.txt`.

Вимоги: Windows 10/11 (64-bit) із WebView2 (вбудовано у Windows 11 та сучасні версії Windows 10; за відсутності завантажується автоматично інсталятором) і Steam + Assetto Corsa.

## Розробка

Вимоги: Windows 10/11, Node.js 26 LTS, Rust stable, Visual Studio Build Tools 2022 (C++), WebView2.

```powershell
npm install
npm run tauri dev      # запуск застосунку в режимі розробки
npm run typecheck      # перевірка типів TypeScript
npm test               # модульні та UI-тести фронтенду (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml   # тести бекенду; також перегенерує src/bindings.ts
```

### Тестування без Assetto Corsa (`dev-tools`)

Створіть тестову теку Assetto Corsa та виберіть її в **Налаштування → Тека гри → Огляд…**:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_ac --features dev-tools -- "$env:TEMP\pitlane-fake-ac"
```

Перевірте повний цикл запуску заїзду із заглушкою виконуваного файлу:

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --example fake_acs --features dev-tools
Copy-Item src-tauri\target\debug\examples\fake_acs.exe "$env:TEMP\pitlane-fake-ac\acs.exe"
$env:PITLANE_AC_DOCS = "$env:TEMP\pitlane-docs"
$env:PITLANE_SKIP_STEAM = "1"
cargo run --manifest-path src-tauri/Cargo.toml --example quick_drive --features dev-tools -- "$env:TEMP\pitlane-fake-ac" "$env:TEMP\pitlane-work"
```

Згенеруйте тестові архіви модів (`.zip`, `.7z`, `.rar`, теку та небезпечний zip) для перевірки сторінки **Моди**:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_mods --features dev-tools -- "$env:TEMP\pitlane-fake-mods"
```

Запустіть локальний макет лобі Kunos + HTTP (`/INFO`, `/JSON`, `/api/details`) + UDP-пінг сервер для сторінки **Онлайн**:

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_online --features dev-tools
```

Після цього вкажіть у **Налаштування → Власна адреса лобі** значення `http://127.0.0.1:18080` (або додайте `127.0.0.1:18081` за IP).

Згенеруйте тестові `.zip`-архіви Custom Shaders Patch (коренева структура та структура JSGME):

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example fake_csp --features dev-tools -- "$env:TEMP\pitlane-fake-csp"
```

Потім виберіть один із них у **Моди → Custom Shaders Patch → Встановити з zip…**.

### Примітки для контриб'юторів

- `src/bindings.ts` генерується з Rust через `tauri-specta` — не редагуйте його вручну; запустіть `cargo test` і закомітьте оновлений файл.
- Мови інтерфейсу — **англійська** та **українська** (`src/i18n/en.json` і `src/i18n/uk.json` — набори ключів мають повністю збігатися; це перевіряє `src/i18n/i18n.test.ts`).
- Перед створенням релізного тегу пройдіть [docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md).
- Архітектуру й специфікації етапів описано в [docs/superpowers/specs/2026-12-05-ac-launcher-design.md](docs/superpowers/specs/2026-12-05-ac-launcher-design.md).

## Ліцензія

Поширюється за ліцензією [GNU General Public License v3.0 або пізнішої версії (GPL-3.0-or-later)](LICENSE) з [додатковим дозволом за розділом 7 GPLv3 для UnRAR](LICENSE-EXCEPTIONS.md). Відомості про сторонні компоненти див. у [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (зокрема ліцензію UnRAR для розпакування `.rar` через `unrar-ng`).
