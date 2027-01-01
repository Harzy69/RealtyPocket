#![cfg_attr(
    all(target_os = "windows", not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod autobackup;
mod bulk_import;
mod duplicate;
mod finance;
mod importer;
mod model;
mod pdf_export;
mod store;
mod update_check;
use model::*;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use store::Store;
use tauri::{Manager, State};
struct AppState {
    store: Rp<Store>,
    test_report: Option<PathBuf>,
    backup_error: Arc<Mutex<Option<String>>>,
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
async fn dashboard(s: State<'_, AppState>, today: String) -> Rp<DashboardStats> {
    let store = s.store()?;
    work(move || store.dashboard(&today)).await
}
#[tauri::command]
fn ui_preferences(s: State<'_, AppState>) -> Rp<UiPreferences> {
    s.store()?.ui_preferences()
}
#[tauri::command]
fn set_ui_preferences(s: State<'_, AppState>, prefs: UiPreferences) -> Rp<UiPreferences> {
    s.store()?.set_ui_preferences(prefs)
}
#[tauri::command]
async fn preview_batch_edit(
    s: State<'_, AppState>,
    ids: Vec<String>,
    patch: BatchPatch,
) -> Rp<BatchResult> {
    let store = s.store()?;
    work(move || store.preview_batch_edit(&ids, &patch)).await
}
#[tauri::command]
async fn batch_edit(
    s: State<'_, AppState>,
    ids: Vec<String>,
    patch: BatchPatch,
) -> Rp<BatchResult> {
    if patch.expected_updated.is_none() {
        return Err("Сначала проверьте изменения выбранных объектов.".into());
    }
    let store = s.store()?;
    work(move || store.batch_edit(&ids, &patch)).await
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
fn list_collections(s: State<'_, AppState>) -> Rp<Vec<Collection>> {
    s.store()?.list_collections()
}
#[tauri::command]
fn create_collection(s: State<'_, AppState>, name: String) -> Rp<Collection> {
    s.store()?.create_collection(&name)
}
#[tauri::command]
fn rename_collection(s: State<'_, AppState>, id: String, name: String) -> Rp<()> {
    s.store()?.rename_collection(&id, &name)
}
#[tauri::command]
fn delete_collection(s: State<'_, AppState>, id: String) -> Rp<()> {
    s.store()?.delete_collection(&id)
}
#[tauri::command]
fn add_to_collection(s: State<'_, AppState>, id: String, entry_ids: Vec<String>) -> Rp<usize> {
    if entry_ids.is_empty() || entry_ids.len() > 100_000 {
        return Err("Выберите от 1 до 100 000 объектов.".into());
    }
    s.store()?.add_to_collection(&id, &entry_ids)
}
#[tauri::command]
fn remove_from_collection(s: State<'_, AppState>, id: String, entry_ids: Vec<String>) -> Rp<usize> {
    if entry_ids.is_empty() || entry_ids.len() > 100_000 {
        return Err("Выберите от 1 до 100 000 объектов.".into());
    }
    s.store()?.remove_from_collection(&id, &entry_ids)
}
#[tauri::command]
fn collection_profile(s: State<'_, AppState>, id: String) -> Rp<CollectionProfile> {
    s.store()?.collection_profile(&id)
}
#[tauri::command]
fn update_collection_profile(
    s: State<'_, AppState>,
    id: String,
    profile: CollectionProfile,
) -> Rp<CollectionProfile> {
    s.store()?.update_collection_profile(&id, profile)
}
#[tauri::command]
async fn match_collection(s: State<'_, AppState>, id: String) -> Rp<Catalog> {
    let store = s.store()?;
    work(move || store.match_collection(&id)).await
}
#[tauri::command]
async fn pick_pdf_logo() -> Rp<Option<String>> {
    work(move || {
        Ok(rfd::FileDialog::new()
            .set_title("Выберите логотип для PDF")
            .add_filter("Изображения", &["png", "jpg", "jpeg"])
            .pick_file()
            .map(|p| p.to_string_lossy().into_owned()))
    })
    .await
}
#[tauri::command]
async fn export_collection_pdf(
    s: State<'_, AppState>,
    id: String,
    ids: Vec<String>,
    options: pdf_export::PdfOptions,
) -> Rp<Option<pdf_export::PdfReport>> {
    let store = s.store()?;
    work(move || {
        let entries = store.collection_entries(&id, &ids)?;
        if entries.is_empty() {
            return Err("В подборке нет объектов.".into());
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("Сохранить презентацию PDF")
            .set_file_name("RealtyPocket-selection.pdf")
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return Ok(None);
        };
        pdf_export::write(&path, &entries, &options).map(Some)
    })
    .await
}
#[tauri::command]
async fn export_collection_excel(s: State<'_, AppState>, id: String) -> Rp<Option<usize>> {
    let store = s.store()?;
    work(move || {
        let ids = store
            .list(&Filters {
                collection_id: id,
                ..Filters::default()
            })?
            .rows
            .into_iter()
            .map(|x| x.id)
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Err("В подборке нет объектов.".into());
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("Сохранить подборку в Excel")
            .set_file_name("RealtyPocket-selection.xlsx")
            .add_filter("Excel", &["xlsx"])
            .save_file()
        else {
            return Ok(None);
        };
        store.export(&ids, &path).map(Some)
    })
    .await
}
#[tauri::command]
fn test_collection_pdf(
    s: State<'_, AppState>,
    id: String,
    ids: Vec<String>,
    options: pdf_export::PdfOptions,
) -> Rp<pdf_export::PdfReport> {
    let d = s
        .test_report
        .as_ref()
        .and_then(|p| p.parent())
        .ok_or("Тестовый режим не активирован.")?;
    let entries = s.store()?.collection_entries(&id, &ids)?;
    pdf_export::write(&d.join("gui-collection.pdf"), &entries, &options)
}
#[tauri::command]
fn list_tags(s: State<'_, AppState>) -> Rp<Vec<String>> {
    s.store()?.list_tags()
}
#[tauri::command]
fn list_saved_searches(s: State<'_, AppState>) -> Rp<Vec<SavedSearch>> {
    s.store()?.list_saved_searches()
}
#[tauri::command]
fn create_saved_search(s: State<'_, AppState>, name: String, filters: Filters) -> Rp<SavedSearch> {
    s.store()?.create_saved_search(&name, &filters)
}
#[tauri::command]
fn rename_saved_search(s: State<'_, AppState>, id: String, name: String) -> Rp<()> {
    s.store()?.rename_saved_search(&id, &name)
}
#[tauri::command]
fn delete_saved_search(s: State<'_, AppState>, id: String) -> Rp<()> {
    s.store()?.delete_saved_search(&id)
}
#[tauri::command]
async fn duplicate_matches(
    s: State<'_, AppState>,
    entry: Entry,
) -> Rp<Vec<duplicate::DuplicateMatch>> {
    let store = s.store()?;
    work(move || {
        Ok(duplicate::find(
            &entry,
            &store.list(&Filters::default())?.rows,
        ))
    })
    .await
}
#[derive(serde::Serialize)]
struct BulkReview {
    preview: bulk_import::Preview,
    duplicates: Vec<(usize, Vec<duplicate::DuplicateMatch>)>,
}
fn review_bulk(store: &Store, path: &Path) -> Rp<BulkReview> {
    let preview = bulk_import::read(path)?;
    let (ids, candidates): (Vec<usize>, Vec<Entry>) = preview
        .rows
        .iter()
        .filter_map(|r| r.entry.as_ref().map(|e| (r.row, e.clone())))
        .unzip();
    let matches = duplicate::find_batch(&candidates, &store.list(&Filters::default())?.rows);
    Ok(BulkReview {
        preview,
        duplicates: ids
            .into_iter()
            .zip(matches)
            .filter(|(_, matches)| !matches.is_empty())
            .collect(),
    })
}
#[tauri::command]
async fn bulk_preview(s: State<'_, AppState>) -> Rp<Option<BulkReview>> {
    let store = s.store()?;
    work(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Выберите таблицу объектов")
            .add_filter("Excel или CSV", &["xlsx", "csv", "tsv"])
            .pick_file()
        else {
            return Ok(None);
        };
        review_bulk(&store, &path).map(Some)
    })
    .await
}
#[tauri::command]
async fn bulk_save(s: State<'_, AppState>, entries: Vec<Entry>) -> Rp<(usize, usize)> {
    if entries.is_empty() || entries.len() > 2000 {
        return Err("Выберите от 1 до 2000 строк.".into());
    }
    let store = s.store()?;
    work(move || store.bulk_save(entries)).await
}
#[tauri::command]
fn test_bulk_preview(s: State<'_, AppState>) -> Rp<BulkReview> {
    let report = s
        .test_report
        .as_ref()
        .ok_or("Тестовый режим не активирован.")?;
    let dir = report.parent().ok_or("Нет папки теста.")?;
    let path = dir.join("gui-bulk-fixture.csv");
    std::fs::write(&path, "Название;Ссылка;ЖК;Адрес;Цена;Площадь;Комнаты\nQA Импорт;https://example.invalid/bulk;QA ЖК;Тестовая;12500000;50;2\nДублирующая ссылка;https://example.invalid/legacy?utm_source=qa;Другой;Тестовая;9800000;37,8;1\n;bad-url;;;;;\n").map_err(err)?;
    review_bulk(&s.store()?, &path)
}
#[tauri::command]
fn price_history(s: State<'_, AppState>, id: String) -> Rp<Vec<PriceChange>> {
    s.store()?.price_history(&id)
}

#[tauri::command]
fn record_check(s: State<'_, AppState>, id: String, status: String) -> Rp<Entry> {
    s.store()?.record_check(&id, &status)
}
#[tauri::command]
fn check_history(s: State<'_, AppState>, id: String) -> Rp<Vec<CheckEvent>> {
    s.store()?.check_history(&id)
}
#[tauri::command]
fn due_reminders(s: State<'_, AppState>, today: String) -> Rp<Vec<Reminder>> {
    s.store()?.due_reminders(&today)
}
#[tauri::command]
fn mortgage_calc(
    price: f64,
    down_payment: f64,
    annual_rate: f64,
    months: u32,
) -> Rp<finance::MortgageResult> {
    finance::mortgage(price, down_payment, annual_rate, months)
}
#[tauri::command]
fn installment_calc(price: f64, down_payment: f64, months: u32) -> Rp<finance::InstallmentResult> {
    finance::installment(price, down_payment, months)
}

#[derive(serde::Serialize)]
struct BackupStatus {
    latest: Option<String>,
    warning: Option<String>,
}
#[tauri::command]
async fn backup_status(s: State<'_, AppState>) -> Rp<BackupStatus> {
    let path = s.store()?.path();
    let warning = s.backup_error.lock().map_err(err)?.clone();
    work(move || {
        Ok(BackupStatus {
            latest: autobackup::latest(&path)?.map(|p| p.to_string_lossy().into_owned()),
            warning,
        })
    })
    .await
}
#[tauri::command]
async fn backup_now(s: State<'_, AppState>) -> Rp<String> {
    let path = s.store()?.path();
    let backup_error = s.backup_error.clone();
    work(move || {
        let copy = autobackup::manual(&path)?;
        if let Ok(mut state) = backup_error.lock() {
            *state = None;
        }
        Ok(copy.to_string_lossy().into_owned())
    })
    .await
}
#[tauri::command]
async fn backup_folder(s: State<'_, AppState>) -> Rp<()> {
    let path = s.store()?.path();
    work(move || open::that(autobackup::folder(&path)?).map_err(err)).await
}
#[tauri::command]
async fn recover_copy(s: State<'_, AppState>) -> Rp<Option<String>> {
    let db = s.store()?.path();
    work(move || {
        let Some(snapshot) = rfd::FileDialog::new()
            .set_title("Выберите полную SQLite-копию (текущая база не изменится)")
            .set_directory(autobackup::folder(&db)?)
            .add_filter("SQLite", &["sqlite3"])
            .pick_file()
        else {
            return Ok(None);
        };
        let recovery = autobackup::recover_copy(&db, &snapshot)?;
        let exe = std::env::current_exe().map_err(err)?;
        std::process::Command::new(exe)
            .arg("--data-dir")
            .arg(&recovery)
            .spawn()
            .map_err(|e| {
                format!(
                    "Копия сохранена в {}. Не удалось открыть отдельное окно: {e}",
                    recovery.display()
                )
            })?;
        Ok(Some(format!(
            "Восстановленная копия открыта отдельно: {}",
            recovery.display()
        )))
    })
    .await
}

#[tauri::command]
fn get_theme(s: State<'_, AppState>) -> Rp<String> {
    s.store()?.theme()
}
#[tauri::command]
fn set_theme(s: State<'_, AppState>, theme: String) -> Rp<()> {
    s.store()?.set_theme(&theme)
}
fn require_online(s: &AppState) -> Rp<()> {
    if s.store()?.offline_mode()? {
        Err("Включён режим без интернета. Отключите его для сетевых действий.".into())
    } else {
        Ok(())
    }
}
#[tauri::command]
fn get_offline_mode(s: State<'_, AppState>) -> Rp<bool> {
    s.store()?.offline_mode()
}
#[tauri::command]
fn set_offline_mode(s: State<'_, AppState>, enabled: bool) -> Rp<()> {
    s.store()?.set_offline_mode(enabled)
}
#[tauri::command]
async fn check_update(s: State<'_, AppState>) -> Rp<update_check::UpdateInfo> {
    require_online(&s)?;
    work(update_check::check).await
}
#[tauri::command]
fn test_update_fixture(s: State<'_, AppState>) -> Rp<update_check::UpdateInfo> {
    if s.test_report.is_none() {
        return Err("Тестовый режим не активирован.".into());
    }
    let body = serde_json::json!({"tag_name":"v10.1.0","html_url":"https://github.com/Harzy69/RealtyPocket/releases/tag/v10.1.0","draft":false,"prerelease":false,"assets":[{"name":"RealtyPocket-10.1.0-Windows-x64.zip","state":"uploaded","size":1000,"digest":"sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","browser_download_url":"https://github.com/Harzy69/RealtyPocket/releases/download/v10.1.0/RealtyPocket-10.1.0-Windows-x64.zip"}]});
    update_check::parse(&body.to_string(), env!("CARGO_PKG_VERSION"))
}
#[tauri::command]
async fn import_url(s: State<'_, AppState>, url: String) -> Rp<Entry> {
    require_online(&s)?;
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
fn open_link(s: State<'_, AppState>, url: String) -> Rp<()> {
    require_online(&s)?;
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
            let store = dir.and_then(|dir| {
                autobackup::pre_migration(&dir)?;
                Store::init(dir)
            });
            let backup_error = Arc::new(Mutex::new(None));
            if let Ok(s) = &store {
                let db = s.path();
                let state = backup_error.clone();
                std::thread::spawn(move || {
                    loop {
                        let result = autobackup::daily(&db);
                        if let Ok(mut warning) = state.lock() {
                            *warning = result.err();
                        }
                        std::thread::sleep(Duration::from_secs(30 * 60));
                    }
                });
            }
            let test_report = if let (Some(p), Some(d)) = (report.clone(), data_dir.clone()) {
                if report_within(&p, &d) { Some(p) } else { None }
            } else {
                None
            };
            app.manage(AppState {
                store,
                test_report,
                backup_error,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            catalog,
            dashboard,
            ui_preferences,
            set_ui_preferences,
            preview_batch_edit,
            batch_edit,
            detail,
            thumbnail,
            save,
            delete,
            list_collections,
            create_collection,
            rename_collection,
            delete_collection,
            add_to_collection,
            remove_from_collection,
            list_tags,
            collection_profile,
            update_collection_profile,
            match_collection,
            pick_pdf_logo,
            export_collection_pdf,
            export_collection_excel,
            test_collection_pdf,
            list_saved_searches,
            create_saved_search,
            rename_saved_search,
            delete_saved_search,
            duplicate_matches,
            bulk_preview,
            bulk_save,
            test_bulk_preview,
            price_history,
            record_check,
            check_history,
            due_reminders,
            mortgage_calc,
            installment_calc,
            backup_status,
            backup_now,
            backup_folder,
            recover_copy,
            get_theme,
            get_offline_mode,
            set_offline_mode,
            check_update,
            test_update_fixture,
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
