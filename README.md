# RealtyPocket

**Личный каталог недвижимости для риелторов на Windows.**

RealtyPocket помогает сохранять интересные объявления, систематизировать объекты и быстро возвращаться к ним без повторного поиска. Данные хранятся локально в SQLite на вашем компьютере, без аккаунта, API-ключа и подписки.

## Why it matters

RealtyPocket helps real estate agents build a database of properties. It allows them to save properties and use this information later. This saves time by avoiding repeated property searches. The project is designed for real estate agents. I started it for my own work. I was its only user when it was first published.

## Возможности

- Каталог объектов с адресами, ценами, площадью, фотографиями, планировками и заметками.
- Импорт доступных сведений по ссылке или через браузерное расширение.
- Интерфейс Workspace: виртуальная таблица, карточки объектов, панель просмотра, светлая и тёмная темы.
- Поиск, фильтры, статусы и защита от дублей по ссылке.
- Экспорт выбранных объектов в Excel и резервное копирование/восстановление JSON.

## Скачать

[**Releases: версии и загрузки**](https://github.com/Harzy69/RealtyPocket/releases)

Проект предназначен для Windows 10/11 (x64). Скачайте ZIP из релиза, распакуйте всю папку и запустите RealtyPocket.exe. Для работы интерфейса нужен Microsoft Edge WebView2 Runtime, обычно уже установленный в Windows.

## Технологии и документация

- Rust, Tauri 2, SQLite; локальные HTML/CSS/JavaScript.
- [Запуск, импорт, миграция, резервное копирование и сборка](GUIDE.md)
- [MIT License](LICENSE)

Импорт зависит от метаданных исходного сайта: проверяйте извлечённые сведения перед сохранением. Не публикуйте личную базу объектов на GitHub.
