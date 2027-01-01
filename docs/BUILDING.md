# Сборка RealtyPocket для Windows

RealtyPocket — desktop-приложение на Rust, Tauri 2 и локальной SQLite. Интерфейс состоит из обычных HTML/CSS/JavaScript и не требует отдельной сборки npm. Node.js нужен для тестов интерфейса и браузерного расширения.

## Что поддержано

| Система | Состояние |
| --- | --- |
| Windows 10/11, x64 | Готовый установщик и ZIP в [GitHub Releases](https://github.com/Harzy69/RealtyPocket/releases). Это основной проверенный сценарий. |
| Windows x64, MSVC | Основная цель CI: нативная сборка и автоматические тесты. |

Ранее Windows-сборки создавались и проверялись также с Rust GNU-LLVM target x86_64-pc-windows-gnullvm и LLVM-MinGW. Для стандартного локального окружения Tauri на Windows проще следовать инструкции MSVC ниже.

Поддерживаемая платформа — только Windows 10/11 x64. Linux и macOS больше не входят в область поддержки и автоматических проверок. Расширение Chromium требует отдельно установленного совместимого браузера.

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

Запускайте RealtyPocket.exe и сохраняйте рядом WebView2Loader.dll, если файл присутствует в сборке. build.ps1 и build.bat предназначены для Windows. Если проверяете новую сборку, укажите отдельный каталог данных, не рабочую базу:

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

## Тесты JavaScript

Для тестов зависимости npm не нужны.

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

- Единственное обязательное задание — Windows x64 (MSVC).
- Windows runner устанавливает Rust 1.101.0 для нативного target, Node.js 24.24.0, проверяет форматирование, выполняет JavaScript/Rust-тесты и отдельную release-сборку.
- Используются официальные действия, привязанные к проверенным SHA: [checkout v7.0.1](https://github.com/actions/checkout/commit/3d3c42e5aac5ba805825da76410c181273ba90b1), [setup-node v7.2.0](https://github.com/actions/setup-node/commit/8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce). CI использует [официальные GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners), которым не нужен доступ к компьютеру владельца.
- Разрешения токена только contents: read; без секретов, сохранения checkout-учётных данных, общего кэша, публикации артефактов и действий с Releases. CI не выпускает новую версию автоматически. После публикации workflow состояние заданий нужно проверить отдельно.

## Каталог и безопасность

На Windows прежний путь данных сохраняется: %LOCALAPPDATA%/RealtyPocket. Не подменяйте рабочий каталог тестовой копией и не добавляйте реальные SQLite/JSON-базы, фото или резервные копии в GitHub. Для тестов используйте --data-dir и отдельную временную папку.

Режим без сети блокирует предусмотренные приложением сетевые действия; это не замена сетевому экрану ОС. Работа с локальной базой, фильтрами, файлами, импортом ранее скопированных метаданных и экспортом не требует подключения.

Подробности эксплуатации: [GUIDE.md](../GUIDE.md).
