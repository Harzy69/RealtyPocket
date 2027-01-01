# Сборка и переносимость RealtyPocket

RealtyPocket — desktop-приложение на Rust, Tauri 2 и локальной SQLite. Интерфейс состоит из обычных HTML/CSS/JavaScript и не требует отдельной сборки npm. Node.js нужен для тестов интерфейса и браузерного расширения.

## Что поддержано

| Система | Состояние |
| --- | --- |
| Windows 10/11, x64 | Готовый установщик и ZIP в [GitHub Releases](https://github.com/Harzy69/RealtyPocket/releases). Это основной проверенный сценарий. |
| Windows x64, MSVC | Основная цель CI: нативная сборка и автоматические тесты. |
| Linux x64 | Экспериментальная цель CI (Ubuntu 24.04, WebKitGTK). Нет опубликованного DEB/AppImage. |
| macOS arm64 | Экспериментальная цель CI (macOS 15, WKWebView). Нет подписанного/нотарифицированного приложения или DMG. |

Ранее Windows-сборки создавались и проверялись также с Rust GNU-LLVM target x86_64-pc-windows-gnullvm и LLVM-MinGW. Для стандартного локального окружения Tauri на Windows проще следовать инструкции MSVC ниже.

Само наличие Rust/Tauri и сценария CI **не подтверждает работу на другой ОС**. Сборку и тесты Linux/macOS проверяйте по фактическим результатам каждого задания на [GitHub Actions](https://github.com/Harzy69/RealtyPocket/actions). Нативные диалоги, буфер обмена, открытие файлов/ссылок и полноценный интерфейс требуют отдельного ручного тестирования на соответствующей ОС. Расширение Chromium тоже требует отдельно установленного совместимого браузера. Готовые пакеты текущего проекта предназначены для Windows x64; мобильные платформы в эту матрицу не входят.

## Зафиксированное окружение

- Rust: **1.101.0**, зависимости закреплены Cargo.lock.
- Node.js: **24.24.0** для тестов (npm-пакеты не устанавливаются).
- Git, нативный C/C++ toolchain и webview согласно [официальной документации Tauri](https://v2.tauri.app/start/prerequisites/).

Устанавливайте Rust через [официальный rustup](https://rustup.rs/), Node — с [официального сайта Node.js](https://nodejs.org/). Все команды ниже запускаются из корня репозитория.

## Windows x64 (MSVC)

1. Установите [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) с компонентом «Разработка классических приложений на C++», а также [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/), если его нет.
2. Установите Rust и Node.js.
3. Откройте PowerShell в корне проекта:

~~~powershell
rustup toolchain install 1.101.0-x86_64-pc-windows-msvc --profile minimal --component rustfmt
cargo +1.101.0-x86_64-pc-windows-msvc fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo +1.101.0-x86_64-pc-windows-msvc test --locked --release --manifest-path src-tauri/Cargo.toml
cargo +1.101.0-x86_64-pc-windows-msvc build --locked --release --manifest-path src-tauri/Cargo.toml
~~~

Для создания папки dist существующим Windows-скриптом:

~~~powershell
$env:RUSTUP_TOOLCHAIN = '1.101.0-x86_64-pc-windows-msvc'
.\build.ps1
~~~

Запускайте RealtyPocket.exe и сохраняйте рядом WebView2Loader.dll, если файл присутствует в сборке. build.ps1 и build.bat ориентированы на Windows; на Linux/macOS используйте Cargo напрямую. Если проверяете новую сборку, укажите отдельный каталог данных, не рабочую базу:

~~~powershell
$demo = Join-Path $env:TEMP ('RealtyPocket-demo-' + [guid]::NewGuid())
& .\dist\RealtyPocket.exe --data-dir $demo
~~~

## Установщик Windows x64

После проверенной сборки с полным набором файлов в `dist` скачайте официальный [NSIS 3.13 ZIP](https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/nsis-3.13.zip/download), сверьте хэш SHA-256 по [сведениям о лицензии и инструментах](../installer/NSIS-SOURCE.md), распакуйте в отдельную папку (установка NSIS в систему не требуется). Затем из корня проекта:

~~~powershell
.\build-installer.ps1 -NsisDir 'C:\tools\nsis-3.13'
~~~

Сценарий проверяет версию, хэши инструмента, состав `dist` и архитектуру приложения. Для точного контроля проверенного EXE можно добавить `-ExpectedExeSha256 <хэш>`. Мастер установки работает от имени текущего пользователя, сохраняет каталог данных отдельно. Пакет не подписан сертификатом издателя; проверяйте происхождение и SHA-256 на официальной странице релиза.

## Linux (Ubuntu 24.04 x64)

Установите зависимости разработки Tauri для Debian/Ubuntu (для других дистрибутивов см. [официальный список](https://v2.tauri.app/start/prerequisites/#linux)):

~~~bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev build-essential pkg-config \
  curl wget file libxdo-dev libssl-dev \
  libayatana-appindicator3-dev librsvg2-dev
~~~

Проверка кода и сборка для текущей системы:

~~~bash
rustup toolchain install 1.101.0-x86_64-unknown-linux-gnu --profile minimal --component rustfmt
cargo +1.101.0-x86_64-unknown-linux-gnu fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo +1.101.0-x86_64-unknown-linux-gnu test --locked --release --manifest-path src-tauri/Cargo.toml
cargo +1.101.0-x86_64-unknown-linux-gnu build --locked --release --manifest-path src-tauri/Cargo.toml
~~~

При успешной сборке стандартный путь бинарного файла (без CARGO_TARGET_DIR) — src-tauri/target/release/realtypocket. Ручной пробный запуск возможен только в desktop-сессии с работающим WebKitGTK, а для нативных диалогов/буфера обмена также нужна подходящая настройка графической среды:

~~~bash
./src-tauri/target/release/realtypocket --data-dir "$(mktemp -d)"
~~~

Это разработческий запуск, не готовый дистрибутив; графическое поведение не подтверждается одними unit-тестами.

## macOS (Apple Silicon)

Установите Xcode Command Line Tools (или Xcode):

~~~bash
xcode-select --install
~~~

Затем установите Rust и Node.js и выполните:

~~~bash
rustup toolchain install 1.101.0-aarch64-apple-darwin --profile minimal --component rustfmt
cargo +1.101.0-aarch64-apple-darwin fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo +1.101.0-aarch64-apple-darwin test --locked --release --manifest-path src-tauri/Cargo.toml
cargo +1.101.0-aarch64-apple-darwin build --locked --release --manifest-path src-tauri/Cargo.toml
~~~

Для Intel Mac соответствующая цель Rust — x86_64-apple-darwin (не входит в эту матрицу CI). Текущий Tauri config отключает упаковку, поэтому простой бинарник не является полноценным распространяемым macOS-приложением. Для релиза понадобятся отдельные проверки .app, DMG, подписания и notarization в Apple; CI этого не делает.

## Тесты JavaScript

Эти команды одинаковы для трёх платформ; зависимости npm не нужны.

~~~text
node --check ui/app.js
node ui/workspace-test.js
node ui/dashboard-test.js
node ui/shortcuts-test.js
node ui/client-test.js
node ui/geo-test.js
node browser-extension/test.js
~~~

Тесты проверяют интерфейсную логику и разбор страниц на синтетических примерах. Они не подтверждают совместимость со всеми сайтами и не заменяют реальный запуск окна Tauri. Обычный cargo test не запускает игнорируемый сетевой smoke-тест; для CI внешние объявления и личные каталоги не нужны.

## GitHub Actions

Файл [.github/workflows/ci.yml](../.github/workflows/ci.yml) запускается при push в main, при обычном pull request в main и вручную через Run workflow в Actions, если у пользователя есть соответствующий доступ.

- Windows — основное обязательное задание. Linux/macOS — отдельные экспериментальные точки матрицы: failure не блокирует Windows, но в отчёте видно состояние каждой ОС.
- Каждый runner устанавливает Rust 1.101.0 для своего нативного target, Node.js 24.24.0, проверяет форматирование, выполняет JavaScript/Rust-тесты и отдельную release-сборку.
- Используются официальные действия, привязанные к проверенным SHA: [checkout v7.0.1](https://github.com/actions/checkout/commit/3d3c42e5aac5ba805825da76410c181273ba90b1), [setup-node v7.2.0](https://github.com/actions/setup-node/commit/8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce). Матрица использует [официальные GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners), которым не нужен доступ к компьютеру владельца.
- Разрешения токена только contents: read; без секретов, сохранения checkout-учётных данных, общего кэша, публикации артефактов и действий с Releases. CI не выпускает новую версию автоматически. После публикации workflow состояние заданий нужно проверить отдельно.

## Каталог и безопасность

На Windows прежний путь данных сохраняется: %LOCALAPPDATA%/RealtyPocket. На остальных desktop-платформах используется стандартный каталог app_local_data_dir Tauri для com.realtypocket.catalog. Не подменяйте рабочий каталог тестовой копией и не добавляйте реальные SQLite/JSON-базы, фото или резервные копии в GitHub. Для тестов используйте --data-dir и отдельную временную папку.

Режим без сети блокирует предусмотренные приложением сетевые действия; это не замена сетевому экрану ОС. Работа с локальной базой, фильтрами, файлами, импортом ранее скопированных метаданных и экспортом не требует подключения. Для распространения на новой платформе отдельно проверьте пути хранения, резервирование, webview, буфер обмена и диалоги файлов.

Подробности эксплуатации: [GUIDE.md](../GUIDE.md).
