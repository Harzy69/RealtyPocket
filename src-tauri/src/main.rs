#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]
mod importer;
mod model;
mod store;
use model::*;
use std::path::{Path, PathBuf};
use store::Store;
use tauri::{Manager, State};
struct AppState {
    store: Rp<Store>,
    test_report: Option<PathBuf>,
}
impl AppState {
    fn store(&self) -> Rp<Store> {
        self.store.clone()
    }
}
async fn work<T: Send + 'static>(f: impl FnOnce() -> Rp<T> + Send + 'static) -> Rp<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}
#[tauri::command]
fn catalog(s: State<'_, AppState>, filters: Filters) -> Rp<Catalog> {
    s.store()?.list(&filters)
}
#[tauri::command]
fn detail(s: State<'_, AppState>, id: String) -> Rp<Entry> {
    s.store()?.detail(&id)
}
#[tauri::command]
fn thumbnail(s: State<'_, AppState>, id: String) -> Rp<Option<Photo>> {
    s.store()?.thumb(&id)
}
#[tauri::command]
fn save(s: State<'_, AppState>, entry: Entry) -> Rp<Entry> {
    s.store()?.save(entry)
}
#[tauri::command]
fn delete(s: State<'_, AppState>, id: String) -> Rp<()> {
    s.store()?.delete(&id)
}
#[tauri::command]
fn get_theme(s: State<'_, AppState>) -> Rp<String> {
    s.store()?.theme()
}
#[tauri::command]
fn set_theme(s: State<'_, AppState>, theme: String) -> Rp<()> {
    s.store()?.set_theme(&theme)
}
#[tauri::command]
async fn import_url(url: String) -> Rp<Entry> {
    work(move || importer::fetch(&url)).await
}
#[tauri::command]
async fn import_clipboard() -> Rp<Entry> {
    work(|| {
        let mut clipboard = arboard::Clipboard::new().map_err(err)?;
        importer::capture(
            &clipboard
                .get_text()
                .map_err(|_| "Сначала скопируйте объект расширением RealtyPocket.")?,
        )
    })
    .await
}
#[derive(serde::Serialize)]
struct PhotoBatch {
    photos: Vec<Photo>,
    errors: usize,
}
#[tauri::command]
async fn pick_photos(kind: String, remaining: usize) -> Rp<PhotoBatch> {
    if !["Фото", "Планировка"].contains(&kind.as_str()) || remaining == 0 || remaining > 12
    {
        return Err("Не более 12 изображений на объект.".into());
    }
    work(move || {
        let files = rfd::FileDialog::new()
            .set_title("Выберите изображения")
            .add_filter("Изображения", &["jpg", "jpeg", "png", "bmp", "gif", "webp"])
            .pick_files()
            .unwrap_or_default();
        let mut photos = vec![];
        let mut errors = 0;
        for f in files {
            if photos.len() >= remaining {
                errors += 1;
                continue;
            }
            match importer::file_photo(&f, &kind) {
                Ok(p) => photos.push(p),
                Err(_) => errors += 1,
            }
        }
        Ok(PhotoBatch { photos, errors })
    })
    .await
}
fn export_path(s: &Store, mut path: PathBuf, ext: &str) -> Rp<PathBuf> {
    if !path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
    {
        path.set_extension(ext);
    }
    let parent = path.parent().ok_or("Неверная папка.").and_then(|p| {
        p.canonicalize()
            .map_err(|_| "Не удалось открыть выбранную папку.")
    })?;
    let dir = s
        .path()
        .parent()
        .ok_or("Неверная папка базы.")?
        .canonicalize()
        .map_err(err)?;
    if parent
        .to_string_lossy()
        .eq_ignore_ascii_case(&dir.to_string_lossy())
    {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if [
            "catalog.json",
            "catalog.json.bak",
            "catalog-v4.sqlite3",
            "catalog-v4.sqlite3-wal",
            "catalog-v4.sqlite3-shm",
            "theme.txt",
        ]
        .contains(&name.as_str())
        {
            return Err(
                "Выберите другой файл, чтобы не перезаписать рабочую или старую базу.".into(),
            );
        }
    }
    Ok(path)
}
#[tauri::command]
async fn backup(s: State<'_, AppState>) -> Rp<Option<String>> {
    let s = s.store()?;
    work(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Резервная копия каталога")
            .add_filter("JSON", &["json"])
            .set_file_name("realtypocket-backup.json")
            .save_file()
        else {
            return Ok(None);
        };
        let path = export_path(&s, path, "json")?;
        let n = s.backup(&path)?;
        Ok(Some(format!("Сохранена резервная копия: {n} объектов.")))
    })
    .await
}
#[tauri::command]
async fn restore(s: State<'_, AppState>) -> Rp<Option<String>> {
    let s = s.store()?;
    work(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Восстановить из JSON (добавить отсутствующие записи)")
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return Ok(None);
        };
        let (added, skipped) = s.restore(&path)?;
        Ok(Some(format!(
            "Восстановлено: {added}. Уже есть: {skipped}. Существующие записи не изменены."
        )))
    })
    .await
}
#[tauri::command]
async fn excel_export(s: State<'_, AppState>, ids: Vec<String>) -> Rp<Option<String>> {
    let s = s.store()?;
    if ids.is_empty() {
        return Err("Нет объектов для экспорта.".into());
    }
    if ids.len() > 100_000 {
        return Err("Слишком много объектов для одной выгрузки.".into());
    }
    work(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Экспорт объектов Excel")
            .add_filter("Excel", &["xlsx"])
            .set_file_name("realtypocket.xlsx")
            .save_file()
        else {
            return Ok(None);
        };
        let path = export_path(&s, path, "xlsx")?;
        let mut seen = std::collections::HashSet::new();
        let ids = ids
            .into_iter()
            .filter(|x| seen.insert(x.clone()))
            .collect::<Vec<_>>();
        let n = s.export(&ids, &path)?;
        Ok(Some(format!("Экспортировано {n} объектов в Excel.")))
    })
    .await
}
#[tauri::command]
fn open_link(url: String) -> Rp<()> {
    let u = checked_url(&url)?;
    open::that(u.as_str()).map_err(err)
}
#[tauri::command]
fn open_data_folder(s: State<'_, AppState>) -> Rp<()> {
    let path = s.store()?.path();
    open::that(path.parent().ok_or("Папка базы недоступна.")?).map_err(err)
}
#[tauri::command]
fn test_artifacts(s: State<'_, AppState>, ids: Vec<String>) -> Rp<(usize, usize)> {
    let p = s
        .test_report
        .as_ref()
        .ok_or("Тестовый режим не активирован.")?;
    let d = p.parent().ok_or("Нет папки теста.")?;
    let store = s.store()?;
    let a = store.backup(&d.join("gui-backup.json"))?;
    let b = store.export(&ids, &d.join("gui-export.xlsx"))?;
    let (_, skipped) = store.restore(&d.join("gui-backup.json"))?;
    if skipped != a {
        return Err("Backup roundtrip failed".into());
    }
    Ok((a, b))
}
#[tauri::command]
fn test_mode(s: State<'_, AppState>) -> bool {
    s.test_report.is_some()
}
#[tauri::command]
fn test_report(s: State<'_, AppState>, report: String) -> Rp<()> {
    let p = s
        .test_report
        .as_ref()
        .ok_or("Тестовый режим не активирован.")?;
    if report.len() > 16_384 {
        return Err("Отчёт слишком велик.".into());
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, report).map_err(err)?;
    std::fs::rename(tmp, p).map_err(err)
}
fn main() {
    let mut args = std::env::args().skip(1);
    let mut data_dir = None;
    let mut report = None;
    while let Some(k) = args.next() {
        match k.as_str() {
            "--data-dir" => data_dir = args.next().map(PathBuf::from),
            "--test-report" => report = args.next().map(PathBuf::from),
            _ => {}
        }
    }
    // Test mode is only permitted with a separately named data directory; it cannot use the live catalog.
    if report.is_some() && data_dir.is_none() {
        return;
    }
    tauri::Builder::default()
        .setup(move |app| {
            let default_dir = if cfg!(target_os = "windows") {
                std::env::var_os("LOCALAPPDATA")
                    .map(PathBuf::from)
                    .map(|p| p.join("RealtyPocket"))
            } else {
                None
            };
            let dir = data_dir
                .clone()
                .or(default_dir)
                .map(Ok)
                .unwrap_or_else(|| app.path().app_local_data_dir().map_err(err));
            let store = dir.and_then(Store::init);
            let test_report = if let (Some(p), Some(d)) = (report.clone(), data_dir.clone()) {
                if report_within(&p, &d) { Some(p) } else { None }
            } else {
                None
            };
            app.manage(AppState { store, test_report });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            catalog,
            detail,
            thumbnail,
            save,
            delete,
            get_theme,
            set_theme,
            import_url,
            import_clipboard,
            pick_photos,
            backup,
            restore,
            excel_export,
            open_link,
            open_data_folder,
            test_artifacts,
            test_mode,
            test_report
        ])
        .run(tauri::generate_context!())
        .expect("RealtyPocket could not start");
}
fn report_within(p: &Path, d: &Path) -> bool {
    match (
        p.parent().and_then(|p| p.canonicalize().ok()),
        d.canonicalize().ok(),
    ) {
        (Some(p), Some(d)) => p == d,
        _ => false,
    }
}
