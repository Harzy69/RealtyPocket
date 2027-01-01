use crate::model::*;
use rusqlite::{
    Connection, OptionalExtension, TransactionBehavior, params, params_from_iter, types::Value,
};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
    time::Duration,
};
#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}
const DB: &str = "catalog-v4.sqlite3";
const COLS: &str =
    "id,title,link,complex,address,price,area,rooms,status,notes,description,updated";
const SCHEMA:&str="CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS entries(id TEXT PRIMARY KEY,title TEXT NOT NULL,link TEXT NOT NULL,complex TEXT NOT NULL,address TEXT NOT NULL,price TEXT NOT NULL,area TEXT NOT NULL,rooms TEXT NOT NULL,status TEXT NOT NULL,notes TEXT NOT NULL,description TEXT NOT NULL,updated TEXT NOT NULL,link_key TEXT NOT NULL,search_key TEXT NOT NULL,complex_key TEXT NOT NULL,address_key TEXT NOT NULL,price_num REAL,area_num REAL,room_num REAL);
CREATE INDEX IF NOT EXISTS idx_entries_updated ON entries(updated DESC);
CREATE INDEX IF NOT EXISTS idx_entries_link ON entries(link_key);
CREATE INDEX IF NOT EXISTS idx_entries_status ON entries(status);
CREATE INDEX IF NOT EXISTS idx_entries_price ON entries(price_num);
CREATE TABLE IF NOT EXISTS photos(entry_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,seq INTEGER NOT NULL,kind TEXT NOT NULL,data TEXT NOT NULL,PRIMARY KEY(entry_id,seq));";
fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        title: r.get(1)?,
        link: r.get(2)?,
        complex: r.get(3)?,
        address: r.get(4)?,
        price: r.get(5)?,
        area: r.get(6)?,
        rooms: r.get(7)?,
        status: r.get(8)?,
        notes: r.get(9)?,
        description: r.get(10)?,
        updated: r.get(11)?,
        ..Entry::default()
    })
}
fn gallery(c: &Connection, id: &str) -> Rp<Vec<Photo>> {
    let mut stmt = c
        .prepare("SELECT kind,data FROM photos WHERE entry_id=? ORDER BY seq")
        .map_err(err)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(Photo {
                kind: r.get(0)?,
                data: r.get(1)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn put(c: &Connection, e: &Entry) -> Rp<()> {
    let room_num = if e.rooms.to_lowercase().contains("студ") {
        Some(0.0)
    } else {
        number(&e.rooms, false)
    };
    c.execute("INSERT INTO entries(id,title,link,complex,address,price,area,rooms,status,notes,description,updated,link_key,search_key,complex_key,address_key,price_num,area_num,room_num) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET title=excluded.title,link=excluded.link,complex=excluded.complex,address=excluded.address,price=excluded.price,area=excluded.area,rooms=excluded.rooms,status=excluded.status,notes=excluded.notes,description=excluded.description,updated=excluded.updated,link_key=excluded.link_key,search_key=excluded.search_key,complex_key=excluded.complex_key,address_key=excluded.address_key,price_num=excluded.price_num,area_num=excluded.area_num,room_num=excluded.room_num",
 params![e.id,e.title,e.link,e.complex,e.address,e.price,e.area,e.rooms,e.status,e.notes,e.description,e.updated,key(&e.link),e.search_key(),e.complex.to_lowercase(),e.address.to_lowercase(),number(&e.price,true),number(&e.area,false),room_num]).map_err(err)?;
    // Avoid rewriting unchanged gallery. A title/notes edit should update only one row.
    let old = gallery(c, &e.id)?;
    if old != e.photos {
        c.execute("DELETE FROM photos WHERE entry_id=?", [&e.id])
            .map_err(err)?;
        let mut st = c
            .prepare("INSERT INTO photos(entry_id,seq,kind,data) VALUES(?,?,?,?)")
            .map_err(err)?;
        for (i, p) in e.photos.iter().enumerate() {
            st.execute(params![e.id, i as i64, p.kind, p.data])
                .map_err(err)?;
        }
    }
    Ok(())
}
fn read_legacy(path: &Path) -> Rp<Vec<Entry>> {
    let file = File::open(path).map_err(err)?;
    if file.metadata().map_err(err)?.len() > 512 * 1024 * 1024 {
        return Err("JSON-копия превышает 512 МБ. Исходный файл не изменён.".into());
    }
    // Accept optional UTF-8 BOM from manually saved backups.
    use std::io::BufRead;
    let mut r = BufReader::new(file);
    if r.fill_buf().map_err(err)?.starts_with(&[0xEF, 0xBB, 0xBF]) {
        r.consume(3);
    }
    let mut rows: Vec<Entry> = serde_json::from_reader(r).map_err(|e| {
        format!("Не удалось прочитать старый каталог: {e}. Исходный файл сохранён.")
    })?;
    let mut ids = HashSet::new();
    for entry in &mut rows {
        if entry.id.is_empty() || !ids.insert(entry.id.clone()) {
            return Err(
                "В старом каталоге отсутствует или повторяется ID. Исходный файл не изменён."
                    .into(),
            );
        }
        entry.normalize_gallery();
        if entry.status.is_empty() {
            entry.status = "Новый".into()
        }
    }
    Ok(rows)
}
impl Store {
    pub fn init(dir: PathBuf) -> Rp<Self> {
        fs::create_dir_all(&dir).map_err(err)?;
        let s = Self { dir };
        let mut c = s.connect()?;
        c.execute_batch("PRAGMA journal_mode=WAL;").map_err(err)?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        t.execute_batch(SCHEMA).map_err(err)?;
        let migrated: Option<String> = t
            .query_row("SELECT value FROM meta WHERE key='migration_v3'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        if migrated.is_none() {
            let legacy = s.dir.join("catalog.json");
            if legacy.exists() {
                let entries = read_legacy(&legacy)?;
                for e in &entries {
                    put(&t, e)?;
                }
            }
            let theme = fs::read_to_string(s.dir.join("theme.txt")).unwrap_or_default();
            t.execute(
                "INSERT OR IGNORE INTO meta(key,value) VALUES('theme',?)",
                [if theme.trim() == "dark" {
                    "dark"
                } else {
                    "light"
                }],
            )
            .map_err(err)?;
            t.execute(
                "INSERT INTO meta(key,value) VALUES('migration_v3','complete')",
                [],
            )
            .map_err(err)?;
        }
        t.commit().map_err(err)?;
        Ok(s)
    }
    pub fn path(&self) -> PathBuf {
        self.dir.join(DB)
    }
    fn connect(&self) -> Rp<Connection> {
        let c = Connection::open(self.path()).map_err(err)?;
        c.busy_timeout(Duration::from_secs(5)).map_err(err)?;
        c.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
        Ok(c)
    }
    pub fn list(&self, f: &Filters) -> Rp<Catalog> {
        let c = self.connect()?;
        let mut clauses: Vec<String> = vec![];
        let mut args: Vec<Value> = vec![];
        for word in f.query.to_lowercase().split_whitespace() {
            clauses.push("instr(search_key,?)>0".into());
            args.push(Value::Text(word.to_owned()));
        }
        if !f.status.is_empty() && f.status != "Все" {
            clauses.push("status=?".into());
            args.push(Value::Text(f.status.clone()));
        }
        for (col, raw) in [("complex_key", &f.complex), ("address_key", &f.address)] {
            if !raw.trim().is_empty() {
                clauses.push(format!("instr({col},?)>0"));
                args.push(Value::Text(raw.trim().to_lowercase()));
            }
        }
        for (lo, hi, col, price) in [
            (&f.min_price, &f.max_price, "price_num", true),
            (&f.min_area, &f.max_area, "area_num", false),
        ] {
            let parse = |s: &String| -> Rp<Option<f64>> {
                if s.trim().is_empty() {
                    Ok(None)
                } else {
                    number(s, price)
                        .map(Some)
                        .ok_or("Проверьте диапазоны фильтров.".into())
                }
            };
            let l = parse(lo)?;
            let h = parse(hi)?;
            if let (Some(a), Some(b)) = (l, h) {
                if a > b {
                    return Err("Нижняя граница больше верхней.".into());
                }
            }
            if let Some(v) = l {
                clauses.push(format!("{col}>=?"));
                args.push(Value::Real(v));
            }
            if let Some(v) = h {
                clauses.push(format!("{col}<=?"));
                args.push(Value::Real(v));
            }
        }
        if !f.rooms.is_empty() && f.rooms != "Все" {
            if f.rooms == "5+" {
                clauses.push("room_num>=5".into())
            } else {
                let v = if f.rooms == "Студия" {
                    0.0
                } else {
                    number(&f.rooms, false).ok_or("Неверное количество комнат.")?
                };
                clauses.push("room_num=?".into());
                args.push(Value::Real(v));
            }
        }
        let cond = if clauses.is_empty() {
            "1".into()
        } else {
            clauses.join(" AND ")
        };
        let sql = format!(
            "SELECT id,title,complex,address,price,area,rooms,status,updated,link,(SELECT count(*) FROM photos WHERE entry_id=entries.id) FROM entries WHERE {cond} ORDER BY updated DESC,id"
        );
        let mut st = c.prepare(&sql).map_err(err)?;
        let result = st
            .query_map(params_from_iter(args.iter()), |r| {
                Ok(Summary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    complex: r.get(2)?,
                    address: r.get(3)?,
                    price: r.get(4)?,
                    area: r.get(5)?,
                    rooms: r.get(6)?,
                    status: r.get(7)?,
                    updated: r.get(8)?,
                    link: r.get(9)?,
                    photo_count: r.get(10)?,
                })
            })
            .map_err(err)?;
        let rows = result.collect::<Result<Vec<_>, _>>().map_err(err)?;
        let mut st = c
            .prepare("SELECT status,count(*) FROM entries GROUP BY status")
            .map_err(err)?;
        let counts = st
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)? as usize))
            })
            .map_err(err)?
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map_err(err)?;
        Ok(Catalog {
            total: counts.values().sum(),
            favorite: *counts.get("Избранное").unwrap_or(&0),
            review: *counts.get("Рассматриваю").unwrap_or(&0),
            status_counts: counts,
            rows,
        })
    }
    pub fn detail(&self, id: &str) -> Rp<Entry> {
        let c = self.connect()?;
        let mut e = c
            .query_row(
                &format!("SELECT {COLS} FROM entries WHERE id=?"),
                [id],
                from_row,
            )
            .optional()
            .map_err(err)?
            .ok_or("Объект не найден.")?;
        e.photos = gallery(&c, id)?;
        Ok(e)
    }
    pub fn thumb(&self, id: &str) -> Rp<Option<Photo>> {
        let c = self.connect()?;
        c.query_row(
            "SELECT kind,data FROM photos WHERE entry_id=? ORDER BY seq LIMIT 1",
            [id],
            |r| {
                Ok(Photo {
                    kind: r.get(0)?,
                    data: r.get(1)?,
                })
            },
        )
        .optional()
        .map_err(err)
    }
    pub fn save(&self, mut e: Entry) -> Rp<Entry> {
        validate(&mut e)?;
        if e.id.is_empty() {
            e.id = uuid::Uuid::new_v4().to_string()
        }
        e.updated = now();
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let k = key(&e.link);
        if !k.is_empty() {
            let dup: Option<String> = t
                .query_row(
                    "SELECT title FROM entries WHERE link_key=? AND id<>? LIMIT 1",
                    params![k, e.id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(err)?;
            if let Some(d) = dup {
                return Err(format!("Объект с этой ссылкой уже есть: {d}"));
            }
        }
        put(&t, &e)?;
        t.commit().map_err(err)?;
        Ok(e)
    }
    pub fn delete(&self, id: &str) -> Rp<()> {
        let c = self.connect()?;
        if c.execute("DELETE FROM entries WHERE id=?", [id])
            .map_err(err)?
            == 0
        {
            return Err("Объект уже удалён.".into());
        }
        Ok(())
    }
    pub fn theme(&self) -> Rp<String> {
        let c = self.connect()?;
        Ok(
            c.query_row("SELECT value FROM meta WHERE key='theme'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .map_err(err)?
            .unwrap_or("light".into()),
        )
    }
    pub fn set_theme(&self, theme: &str) -> Rp<()> {
        if !["dark", "light"].contains(&theme) {
            return Err("Неверная тема.".into());
        }
        self.connect()?.execute("INSERT INTO meta(key,value) VALUES('theme',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[theme]).map_err(err)?;
        Ok(())
    }
    pub fn backup(&self, path: &Path) -> Rp<usize> {
        let c = self.connect()?;
        let mut st = c
            .prepare(&format!(
                "SELECT {COLS} FROM entries ORDER BY updated DESC,id"
            ))
            .map_err(err)?;
        let result = st.query_map([], from_row).map_err(err)?;
        let mut all = result.collect::<Result<Vec<_>, _>>().map_err(err)?;
        for e in &mut all {
            e.photos = gallery(&c, &e.id)?;
        }
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Неверный путь.")?).map_err(err)?;
        {
            let mut w = BufWriter::new(tmp.as_file_mut());
            serde_json::to_writer(&mut w, &all).map_err(err)?;
            use std::io::Write;
            w.flush().map_err(err)?;
        }
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist(path).map_err(err)?;
        Ok(all.len())
    }
    pub fn restore(&self, path: &Path) -> Rp<(usize, usize)> {
        let rows = read_legacy(path)?;
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let mut added = 0;
        let mut skipped = 0;
        for e in rows {
            let k = key(&e.link);
            let exists: bool = t
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM entries WHERE id=? OR (?<>'' AND link_key=?))",
                    params![e.id, k, k],
                    |r| r.get(0),
                )
                .map_err(err)?;
            if exists {
                skipped += 1
            } else {
                put(&t, &e)?;
                added += 1
            }
        }
        t.commit().map_err(err)?;
        Ok((added, skipped))
    }
    pub fn export(&self, ids: &[String], path: &Path) -> Rp<usize> {
        use rust_xlsxwriter::{Format, Workbook};
        let c = self.connect()?;
        let mut wb = Workbook::new();
        let sheet = wb.add_worksheet();
        let headings = [
            "Объект",
            "ЖК",
            "Адрес",
            "Цена (исходная)",
            "Цена ₽ (число)",
            "Площадь (исходная)",
            "Площадь м² (число)",
            "Комнаты",
            "Статус",
            "Ссылка",
            "Заметки",
            "Описание",
            "Изображения",
            "Обновлено",
        ];
        sheet.set_freeze_panes(1, 0).map_err(err)?;
        let bold = Format::new().set_bold();
        for (i, h) in headings.iter().enumerate() {
            sheet
                .write_string_with_format(0, i as u16, *h, &bold)
                .map_err(err)?;
            sheet
                .set_column_width(
                    i as u16,
                    if matches!(i, 0 | 1 | 2 | 7 | 8 | 9) {
                        28
                    } else {
                        16
                    },
                )
                .map_err(err)?;
        }
        let mut row = 1u32;
        for id in ids {
            let e = c
                .query_row(
                    &format!("SELECT {COLS} FROM entries WHERE id=?"),
                    [id],
                    from_row,
                )
                .optional()
                .map_err(err)?;
            let Some(e) = e else { continue };
            let cells = [
                (0, &e.title),
                (1, &e.complex),
                (2, &e.address),
                (3, &e.price),
                (5, &e.area),
                (7, &e.rooms),
                (8, &e.status),
                (9, &e.link),
                (10, &e.notes),
                (11, &e.description),
                (13, &e.updated),
            ];
            for (col, val) in cells {
                let safe: String = val
                    .chars()
                    .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
                    .take(32760)
                    .collect();
                sheet.write_string(row, col, &safe).map_err(err)?;
            }
            if let Some(n) = number(&e.price, true) {
                sheet.write_number(row, 4, n).map_err(err)?;
            }
            if let Some(n) = number(&e.area, false) {
                sheet.write_number(row, 6, n).map_err(err)?;
            }
            let photos: u32 = c
                .query_row("SELECT count(*) FROM photos WHERE entry_id=?", [id], |r| {
                    r.get(0)
                })
                .map_err(err)?;
            sheet.write_number(row, 12, photos).map_err(err)?;
            row += 1;
        }
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Неверный путь.")?).map_err(err)?;
        wb.save_to_writer(tmp.as_file_mut()).map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist(path).map_err(err)?;
        Ok((row - 1) as usize)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn demo() -> Entry {
        Entry {
            id: "legacy-1".into(),
            title: "ЖК Северный парк".into(),
            link: "https://example.invalid/property".into(),
            complex: "Северный".into(),
            address: "Москва".into(),
            price: "9,5 млн".into(),
            area: "37,5".into(),
            rooms: "1".into(),
            notes: "=HYPERLINK(\"https://example.invalid\")".into(),
            status: "Новый".into(),
            updated: "2026-12-01T10:00:00Z".into(),
            photo: "legacy-image".into(),
            ..Entry::default()
        }
    }
    #[test]
    fn migration_crud_filters_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let orig = tmp.path().join("catalog.json");
        let content = serde_json::to_vec(&vec![demo()]).unwrap();
        fs::write(&orig, &content).unwrap();
        fs::write(tmp.path().join("theme.txt"), "dark").unwrap();
        let s = Store::init(tmp.path().to_path_buf()).unwrap();
        assert_eq!(s.theme().unwrap(), "dark");
        let e = s.detail("legacy-1").unwrap();
        assert_eq!(e.photos[0].data, "legacy-image");
        assert_eq!(fs::read(&orig).unwrap(), content);
        assert_eq!(
            s.list(&Filters {
                query: "сЕвЕрНый моСКва".into(),
                min_price: "9 млн".into(),
                max_area: "40".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .len(),
            1
        );
        assert!(
            s.list(&Filters {
                min_price: "12 млн".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .is_empty()
        );
        let mut dup = e.clone();
        dup.id.clear();
        assert!(s.save(dup).is_err());
        let mut e = s.detail("legacy-1").unwrap();
        e.notes = "записано".into();
        e.photos.push(Photo {
            kind: "Планировка".into(),
            data: "plan".into(),
        });
        s.save(e).unwrap();
        assert_eq!(s.detail("legacy-1").unwrap().photos.len(), 2);
        let new = s
            .save(Entry {
                title: "Новый объект".into(),
                status: "Избранное".into(),
                ..Entry::default()
            })
            .unwrap();
        assert_eq!(s.list(&Filters::default()).unwrap().total, 2);
        let backup = tmp.path().join("backup.json");
        assert_eq!(s.backup(&backup).unwrap(), 2);
        let xlsx = tmp.path().join("test.xlsx");
        assert_eq!(
            s.export(&[new.id.clone(), "legacy-1".into()], &xlsx)
                .unwrap(),
            2
        );
        assert!(fs::read(&xlsx).unwrap().starts_with(b"PK"));
        assert_eq!(s.restore(&backup).unwrap(), (0, 2));
        s.delete(&new.id).unwrap();
        assert_eq!(s.restore(&backup).unwrap(), (1, 1));
        assert_eq!(s.list(&Filters::default()).unwrap().total, 2);
        s.set_theme("light").unwrap();
        let again = Store::init(tmp.path().to_path_buf()).unwrap();
        assert_eq!(again.theme().unwrap(), "light");
        assert_eq!(again.detail("legacy-1").unwrap().notes, "записано");
        assert_eq!(fs::read(&orig).unwrap(), content);
    }
    #[test]
    fn malformed_migration_keeps_original() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("catalog.json");
        fs::write(&p, b"bad").unwrap();
        assert!(Store::init(t.path().to_path_buf()).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"bad");
        fs::write(&p, b"[]").unwrap();
        assert!(Store::init(t.path().to_path_buf()).is_ok());
    }
}
