//! Local, complete SQLite snapshots. Never replace the live database.
use crate::model::{Rp, err};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use time::{Date, Month, OffsetDateTime};
use uuid::Uuid;

const DB_NAME: &str = "catalog-v4.sqlite3";
const AUTO_PREFIX: &str = "realtypocket-auto-";
const MANUAL_PREFIX: &str = "realtypocket-manual-";
const MIGRATION_VERSION: u32 = 10;

fn pre_prefix(version: u32) -> String {
    format!("realtypocket-pre-v{version}-")
}
const RETAIN_DAYS: usize = 14;

fn read_only(path: &Path) -> Rp<Connection> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    c.busy_timeout(Duration::from_secs(10)).map_err(err)?;
    Ok(c)
}

fn parent(db: &Path) -> Rp<&Path> {
    db.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "Не удалось определить папку каталога.".into())
}

pub fn folder(db: &Path) -> Rp<PathBuf> {
    let dest = parent(db)?.join("backups");
    fs::create_dir_all(&dest).map_err(err)?;
    Ok(dest)
}

fn has_table(c: &Connection, name: &str) -> Rp<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
        [name],
        |r| r.get(0),
    )
    .map_err(err)
}

fn ensure_catalog(c: &Connection) -> Rp<()> {
    for name in ["meta", "entries", "photos"] {
        if !has_table(c, name)? {
            return Err("Файл не является каталогом RealtyPocket.".into());
        }
    }
    Ok(())
}

fn check_integrity(c: &Connection) -> Rp<()> {
    let result: String = c
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(err)?;
    if result != "ok" {
        return Err("SQLite обнаружил повреждение резервной копии.".into());
    }
    Ok(())
}

/// Run SQLite snapshot creation on a read-only source, including committed WAL
/// data. Verify the complete snapshot before publishing it without overwrites.
fn write_snapshot(source: &Path, target: &Path) -> Rp<()> {
    if target.try_exists().map_err(err)? {
        return Err("Резервная копия уже существует и не будет заменена.".into());
    }
    let dir = parent(target)?;
    let temp = tempfile::Builder::new()
        .prefix(".realtypocket-snapshot-")
        .tempfile_in(dir)
        .map_err(err)?
        .into_temp_path();
    let dest = temp
        .to_str()
        .ok_or_else(|| "Путь к резервной копии не поддерживается.".to_string())?;
    {
        let c = read_only(source)?;
        ensure_catalog(&c)?;
        // SQLite understands a bound filename expression in VACUUM INTO.
        c.execute("VACUUM INTO ?1", [dest]).map_err(err)?;
    }
    {
        let snapshot = read_only(&temp)?;
        ensure_catalog(&snapshot)?;
        check_integrity(&snapshot)?;
    }
    // VACUUM INTO does not fsync the output, so sync it before publication.
    OpenOptions::new()
        .write(true)
        .open(&temp)
        .map_err(err)?
        .sync_all()
        .map_err(err)?;
    temp.persist_noclobber(target).map_err(|e| err(e.error))?;
    Ok(())
}

fn day(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn valid_date(value: &str) -> bool {
    if value.len() != 10
        || !value.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year = value[..4].parse::<i32>().unwrap_or(0);
    let month = value[5..7].parse::<u8>().unwrap_or(0);
    let day = value[8..].parse::<u8>().unwrap_or(0);
    Month::try_from(month)
        .ok()
        .is_some_and(|m| Date::from_calendar_date(year, m, day).is_ok())
}

fn auto_name(name: &str) -> bool {
    name.strip_prefix(AUTO_PREFIX)
        .and_then(|s| s.strip_suffix(".sqlite3"))
        .is_some_and(valid_date)
}

fn unique_name(name: &str, prefix: &str) -> bool {
    let Some(stem) = name
        .strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(".sqlite3"))
    else {
        return false;
    };
    stem.split_once('_')
        .is_some_and(|(date, id)| valid_date(date) && Uuid::parse_str(id).is_ok())
}

fn is_backup(name: &str) -> bool {
    auto_name(name)
        || unique_name(name, MANUAL_PREFIX)
        || (5..=MIGRATION_VERSION).any(|version| unique_name(name, &pre_prefix(version)))
}

fn new_unique_path(db: &Path, prefix: &str) -> Rp<PathBuf> {
    let date = day(OffsetDateTime::now_utc().date());
    Ok(folder(db)?.join(format!("{prefix}{date}_{}.sqlite3", Uuid::new_v4())))
}

/// Safety copy before the current additive migration. A failed prior attempt may
/// have left a stale copy while the user continued editing the previous version, so make a new
/// one until the successful migration marker exists.
pub fn pre_migration(dir: &Path) -> Rp<Option<PathBuf>> {
    let db = dir.join(DB_NAME);
    if !db.try_exists().map_err(err)? {
        return Ok(None);
    }
    {
        let c = read_only(&db)?;
        if !has_table(&c, "meta")? {
            // An interrupted v4 first launch can leave an empty SQLite file.
            // If it contains any real schema, do not modify it blindly.
            let tables: i64 = c
                .query_row(
                    "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'",
                    [],
                    |r| r.get(0),
                )
                .map_err(err)?;
            if tables == 0 {
                return Ok(None);
            }
            return Err("Существующая база не распознана; миграция остановлена.".into());
        }
        let marker: Option<String> = c
            .query_row(
                "SELECT value FROM meta WHERE key=?1",
                [format!("migration_v{MIGRATION_VERSION}")],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if marker.as_deref() == Some("complete") {
            return Ok(None);
        }
    }
    let dest = new_unique_path(&db, &pre_prefix(MIGRATION_VERSION))?;
    write_snapshot(&db, &dest)?;
    Ok(Some(dest))
}

/// Automatic copies use a deterministic UTC date. If another process already
/// published today's validated copy, do not overwrite or create a duplicate.
pub fn daily(db: &Path) -> Rp<Option<PathBuf>> {
    daily_at(db, OffsetDateTime::now_utc().date())
}

fn daily_at(db: &Path, date: Date) -> Rp<Option<PathBuf>> {
    let dir = folder(db)?;
    let target = dir.join(format!("{AUTO_PREFIX}{}.sqlite3", day(date)));
    if target.try_exists().map_err(err)? {
        ensure_catalog(&read_only(&target)?)?;
        return Ok(None);
    }
    if let Err(failure) = write_snapshot(db, &target) {
        // A sibling instance may win the atomic no-clobber publication.
        if target.try_exists().map_err(err)? && ensure_catalog(&read_only(&target)?).is_ok() {
            return Ok(None);
        }
        return Err(failure);
    }
    prune(&dir).map_err(|why| format!("Копия сохранена, но не удалены старые автокопии: {why}"))?;
    Ok(Some(target))
}

fn prune(dir: &Path) -> Rp<()> {
    let mut automatic = Vec::new();
    for entry in fs::read_dir(dir).map_err(err)? {
        let e = entry.map_err(err)?;
        // The reserved date-named automatic namespace only. Never prune user
        // files, symlinks, manual backups, or pre-migration safety copies.
        if e.file_type().map_err(err)?.is_file()
            && e.file_name().to_str().is_some_and(auto_name)
            && read_only(&e.path())
                .and_then(|c| ensure_catalog(&c))
                .is_ok()
        {
            automatic.push(e.path());
        }
    }
    automatic.sort_unstable_by(|a, b| b.file_name().cmp(&a.file_name()));
    for path in automatic.iter().skip(RETAIN_DAYS) {
        if let Err(e) = fs::remove_file(path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(err(e));
            }
        }
    }
    Ok(())
}

pub fn manual(db: &Path) -> Rp<PathBuf> {
    let dest = new_unique_path(db, MANUAL_PREFIX)?;
    write_snapshot(db, &dest)?;
    Ok(dest)
}

/// Latest recognized complete snapshot; incomplete temporary files are absent
/// from the namespace. Full integrity verification is repeated on recovery.
pub fn latest(db: &Path) -> Rp<Option<PathBuf>> {
    let dir = parent(db)?.join("backups");
    if !dir.try_exists().map_err(err)? {
        return Ok(None);
    }
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(dir).map_err(err)? {
        let e = entry.map_err(err)?;
        if !e.file_type().map_err(err)?.is_file()
            || !e.file_name().to_str().is_some_and(is_backup)
            || read_only(&e.path())
                .and_then(|c| ensure_catalog(&c))
                .is_err()
        {
            continue;
        }
        let modified = e.metadata().map_err(err)?.modified().map_err(err)?;
        let candidate = (modified, e.path());
        if newest.as_ref().is_none_or(|prior| candidate > *prior) {
            newest = Some(candidate);
        }
    }
    Ok(newest.map(|(_, path)| path))
}

/// Copy a user-selected SQLite backup to an isolated catalog folder. The
/// current catalog and chosen backup are never replaced or removed.
pub fn recover_copy(db: &Path, snapshot: &Path) -> Rp<PathBuf> {
    if snapshot.canonicalize().map_err(err)? == db.canonicalize().map_err(err)? {
        return Err("Выберите резервную копию, а не текущую базу.".into());
    }
    {
        let c = read_only(snapshot)?;
        ensure_catalog(&c)?;
        check_integrity(&c)?;
    }
    let dir = parent(db)?.join(format!("recovery-{}", Uuid::new_v4()));
    fs::create_dir(&dir).map_err(err)?;
    if let Err(e) = write_snapshot(snapshot, &dir.join(DB_NAME)) {
        // Clean up this known-new empty directory only, never recurse.
        let _ = fs::remove_dir(&dir);
        return Err(e);
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn fixture(path: &Path) -> Connection {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE entries(id TEXT PRIMARY KEY, price INTEGER);
             CREATE TABLE photos(entry_id TEXT, data BLOB);
             CREATE TABLE collections(id TEXT, name TEXT);
             CREATE TABLE price_history(entry_id TEXT, price INTEGER);
             INSERT INTO entries VALUES('demo',100);
             INSERT INTO photos VALUES('demo',X'001122');
             INSERT INTO collections VALUES('demo-folder','Sample');
             INSERT INTO price_history VALUES('demo',100),( 'demo',200);",
        )
        .unwrap();
        c
    }

    fn date(d: u8) -> Date {
        Date::from_calendar_date(2027, Month::January, d).unwrap()
    }

    #[test]
    fn complete_wal_snapshot_and_safe_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_NAME);
        let source = fixture(&db);
        // Keep the connection alive with committed records still in the WAL.
        source.execute("UPDATE entries SET price=200", []).unwrap();
        assert!(db.with_file_name(format!("{DB_NAME}-wal")).exists());
        let target = daily_at(&db, date(1)).unwrap().unwrap();
        assert!(daily_at(&db, date(1)).unwrap().is_none());
        let snapshot = read_only(&target).unwrap();
        let price: i64 = snapshot
            .query_row("SELECT price FROM entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(price, 200);
        let image: Vec<u8> = snapshot
            .query_row("SELECT data FROM photos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(image, vec![0x00, 0x11, 0x22]);
        let name: String = snapshot
            .query_row("SELECT name FROM collections", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Sample");
        let history: i64 = snapshot
            .query_row("SELECT count(*) FROM price_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(history, 2);
        drop(snapshot);
        source.execute("UPDATE entries SET price=300", []).unwrap();
        let recovered = recover_copy(&db, &target).unwrap();
        let recovered_db = read_only(&recovered.join(DB_NAME)).unwrap();
        let recovered_price: i64 = recovered_db
            .query_row("SELECT price FROM entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(recovered_price, 200);
        let live_price: i64 = source
            .query_row("SELECT price FROM entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(live_price, 300);
        assert!(recover_copy(&db, &db).is_err());
    }

    #[test]
    fn pre_migration_only_until_success_and_retention_only_automatic() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_NAME);
        assert!(pre_migration(dir.path()).unwrap().is_none());
        let source = fixture(&db);
        let mut old_pre = Vec::new();
        for previous in 5..MIGRATION_VERSION {
            source
                .execute(
                    "INSERT INTO meta VALUES(?1,'complete')",
                    [format!("migration_v{previous}")],
                )
                .unwrap();
            let copy = new_unique_path(&db, &pre_prefix(previous)).unwrap();
            write_snapshot(&db, &copy).unwrap();
            assert!(is_backup(copy.file_name().unwrap().to_str().unwrap()));
            old_pre.push(copy);
        }
        assert!(old_pre.contains(&latest(&db).unwrap().unwrap()));
        // Previous-version completion must not suppress the current safety copy.
        let pre = pre_migration(dir.path()).unwrap().unwrap();
        assert!(
            pre.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(&pre_prefix(MIGRATION_VERSION))
        );
        source
            .execute(
                "INSERT INTO meta VALUES(?1,'complete')",
                [format!("migration_v{MIGRATION_VERSION}")],
            )
            .unwrap();
        assert!(pre_migration(dir.path()).unwrap().is_none());
        let manual = manual(&db).unwrap();
        let folder = folder(&db).unwrap();
        let unrelated = folder.join("my-personal-backup.sqlite3");
        let malformed = folder.join("realtypocket-auto-2027-01-00.sqlite3");
        fs::write(&unrelated, b"private").unwrap();
        fs::write(&malformed, b"private").unwrap();
        for n in 1..=16 {
            daily_at(&db, date(n)).unwrap().unwrap();
        }
        assert!(
            !folder
                .join(format!("{AUTO_PREFIX}2027-01-01.sqlite3"))
                .exists()
        );
        assert!(
            !folder
                .join(format!("{AUTO_PREFIX}2027-01-02.sqlite3"))
                .exists()
        );
        assert!(
            folder
                .join(format!("{AUTO_PREFIX}2027-01-03.sqlite3"))
                .exists()
        );
        let count = fs::read_dir(&folder)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_str()
                    .is_some_and(auto_name)
            })
            .count();
        assert_eq!(count, RETAIN_DAYS);
        assert!(manual.exists());
        assert!(pre.exists());
        assert!(old_pre.iter().all(|p| p.exists()));
        assert_eq!(fs::read(unrelated).unwrap(), b"private");
        assert_eq!(fs::read(malformed).unwrap(), b"private");
        assert!(latest(&db).unwrap().is_some());
    }

    #[test]
    fn failure_does_not_replace_backup_or_database() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_NAME);
        let _source = fixture(&db);
        let folder = folder(&db).unwrap();
        let reserved = folder.join(format!("{AUTO_PREFIX}2027-01-01.sqlite3"));
        fs::write(&reserved, b"keep existing").unwrap();
        assert!(daily_at(&db, date(1)).is_err());
        assert_eq!(fs::read(&reserved).unwrap(), b"keep existing");
        assert!(recover_copy(&db, &reserved).is_err());
        assert_eq!(
            read_only(&db)
                .unwrap()
                .query_row("SELECT count(*) FROM entries", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        let bad_source = dir.path().join("bad.sqlite3");
        fs::write(&bad_source, b"not a database").unwrap();
        assert!(manual(&bad_source).is_err());
        assert!(latest(&db).unwrap().is_none());
    }
}
