use crate::model::*;
use rusqlite::{
    Connection, OptionalExtension, TransactionBehavior, params, params_from_iter, types::Value,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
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
CREATE TABLE IF NOT EXISTS photos(entry_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,seq INTEGER NOT NULL,kind TEXT NOT NULL,data TEXT NOT NULL,PRIMARY KEY(entry_id,seq));
CREATE TABLE IF NOT EXISTS collections(id TEXT PRIMARY KEY,name TEXT NOT NULL,name_key TEXT NOT NULL UNIQUE);
CREATE TABLE IF NOT EXISTS collection_members(collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,entry_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,PRIMARY KEY(collection_id,entry_id));
CREATE INDEX IF NOT EXISTS idx_collection_members_entry ON collection_members(entry_id);
CREATE TABLE IF NOT EXISTS price_history(entry_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,seq INTEGER NOT NULL,changed_at TEXT NOT NULL,old_price REAL,new_price REAL NOT NULL,old_price_text TEXT,new_price_text TEXT NOT NULL,PRIMARY KEY(entry_id,seq));
CREATE TABLE IF NOT EXISTS entry_extras(entry_id TEXT PRIMARY KEY NOT NULL REFERENCES entries(id) ON DELETE CASCADE,tags_json TEXT NOT NULL,fields_json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS entry_tags(entry_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,tag TEXT NOT NULL,tag_key TEXT NOT NULL,PRIMARY KEY(entry_id,tag_key));
CREATE INDEX IF NOT EXISTS idx_entry_tags_key ON entry_tags(tag_key);
CREATE TABLE IF NOT EXISTS entry_custom_search(entry_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,name_key TEXT NOT NULL,value_key TEXT NOT NULL,PRIMARY KEY(entry_id,name_key));
CREATE INDEX IF NOT EXISTS idx_entry_custom_name ON entry_custom_search(name_key);
CREATE TABLE IF NOT EXISTS saved_searches(id TEXT PRIMARY KEY,name TEXT NOT NULL,name_key TEXT NOT NULL UNIQUE,filters_json TEXT NOT NULL);";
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
    put_core(c, e)?;
    let tags_json = serde_json::to_string(&e.tags).map_err(err)?;
    let fields_json = serde_json::to_string(&e.custom_fields).map_err(err)?;
    let old: Option<(String, String)> = c
        .query_row(
            "SELECT tags_json,fields_json FROM entry_extras WHERE entry_id=?",
            [&e.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?;
    if old
        .as_ref()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .unwrap_or(("[]", "[]"))
        == (tags_json.as_str(), fields_json.as_str())
    {
        return Ok(());
    }
    if e.tags.is_empty() && e.custom_fields.is_empty() {
        c.execute("DELETE FROM entry_extras WHERE entry_id=?", [&e.id])
            .map_err(err)?;
    } else {
        c.execute("INSERT INTO entry_extras(entry_id,tags_json,fields_json) VALUES(?,?,?) ON CONFLICT(entry_id) DO UPDATE SET tags_json=excluded.tags_json,fields_json=excluded.fields_json",params![e.id,tags_json,fields_json]).map_err(err)?;
    }
    c.execute("DELETE FROM entry_tags WHERE entry_id=?", [&e.id])
        .map_err(err)?;
    c.execute("DELETE FROM entry_custom_search WHERE entry_id=?", [&e.id])
        .map_err(err)?;
    for tag in &e.tags {
        c.execute(
            "INSERT INTO entry_tags(entry_id,tag,tag_key) VALUES(?,?,?)",
            params![e.id, tag, tag.to_lowercase()],
        )
        .map_err(err)?;
    }
    for field in &e.custom_fields {
        c.execute(
            "INSERT INTO entry_custom_search(entry_id,name_key,value_key) VALUES(?,?,?)",
            params![e.id, field.name.to_lowercase(), field.value.to_lowercase()],
        )
        .map_err(err)?;
    }
    Ok(())
}
fn load_extras(c: &Connection, e: &mut Entry) -> Rp<()> {
    if let Some((tags, fields)) = c
        .query_row(
            "SELECT tags_json,fields_json FROM entry_extras WHERE entry_id=?",
            [&e.id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(err)?
    {
        e.tags = serde_json::from_str(&tags).map_err(err)?;
        e.custom_fields = serde_json::from_str(&fields).map_err(err)?;
    }
    Ok(())
}
fn json_col<T: serde::de::DeserializeOwned>(
    r: &rusqlite::Row<'_>,
    idx: usize,
) -> rusqlite::Result<T> {
    let raw: String = r.get(idx)?;
    serde_json::from_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
    })
}
fn put_core(c: &Connection, e: &Entry) -> Rp<()> {
    let room_num = if e.rooms.to_lowercase().contains("студ") {
        Some(0.0)
    } else {
        number(&e.rooms, false)
    };
    c.execute("INSERT INTO entries(id,title,link,complex,address,price,area,rooms,status,notes,description,updated,link_key,search_key,complex_key,address_key,price_num,area_num,room_num) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET title=excluded.title,link=excluded.link,complex=excluded.complex,address=excluded.address,price=excluded.price,area=excluded.area,rooms=excluded.rooms,status=excluded.status,notes=excluded.notes,description=excluded.description,updated=excluded.updated,link_key=excluded.link_key,search_key=excluded.search_key,complex_key=excluded.complex_key,address_key=excluded.address_key,price_num=excluded.price_num,area_num=excluded.area_num,room_num=excluded.room_num",
 params![e.id,e.title,e.link,e.complex,e.address,e.price,e.area,e.rooms,e.status,e.notes,e.description,e.updated,key(&e.link),e.search_key(),e.complex.to_lowercase(),e.address.to_lowercase(),number(&e.price,true),area_number(&e.area),room_num]).map_err(err)?;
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
fn collection_name(name: &str) -> Rp<(String, String)> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err("Введите название подборки (1–120 символов).".into());
    }
    Ok((name.into(), name.to_lowercase()))
}

fn saved_search_name(name: &str) -> Rp<(String, String)> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err("Введите название сохранённого поиска (1–120 символов).".into());
    }
    Ok((name.into(), name.to_lowercase()))
}
fn filters_json(filters: &Filters) -> Rp<String> {
    let json = serde_json::to_string(filters).map_err(err)?;
    if json.len() > 64 * 1024 {
        return Err("Сохранённый поиск содержит слишком длинные фильтры.".into());
    }
    Ok(json)
}
fn saved_searches(c: &Connection) -> Rp<Vec<SavedSearch>> {
    let mut st = c
        .prepare("SELECT id,name,filters_json FROM saved_searches ORDER BY name_key,id")
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            Ok(SavedSearch {
                id: r.get(0)?,
                name: r.get(1)?,
                filters: json_col(r, 2)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn check_collection(c: &Connection, id: &str) -> Rp<()> {
    let exists: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM collections WHERE id=?)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !exists {
        return Err("Подборка не найдена.".into());
    }
    Ok(())
}

fn price_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PriceChange> {
    Ok(PriceChange {
        changed_at: r.get(0)?,
        old_price: r.get(1)?,
        new_price: r.get(2)?,
        old_price_text: r.get(3)?,
        new_price_text: r.get(4)?,
    })
}

fn price_changes(c: &Connection, id: &str) -> Rp<Vec<PriceChange>> {
    let mut st = c.prepare("SELECT changed_at,old_price,new_price,old_price_text,new_price_text FROM price_history WHERE entry_id=? ORDER BY seq DESC").map_err(err)?;
    let rows = st.query_map([id], price_from_row).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

fn insert_price(c: &Connection, id: &str, change: &PriceChange) -> Rp<()> {
    c.execute(
        "INSERT INTO price_history(entry_id,seq,changed_at,old_price,new_price,old_price_text,new_price_text)
         VALUES(?,COALESCE((SELECT MAX(seq)+1 FROM price_history WHERE entry_id=?),0),?,?,?,?,?)",
        params![id,id,change.changed_at,change.old_price,change.new_price,change.old_price_text,change.new_price_text],
    ).map_err(err)?;
    Ok(())
}

/// Only observations of known numeric prices are recorded. Formatting-only
/// changes and temporarily missing prices must not create artificial history.
fn observe_price(c: &Connection, id: &str, raw: &str, observed_at: &str) -> Rp<()> {
    let Some(new_price) = number(raw, true) else {
        return Ok(());
    };
    let previous: Option<(f64,String)> = c.query_row(
        "SELECT new_price,new_price_text FROM price_history WHERE entry_id=? ORDER BY seq DESC LIMIT 1",
        [id], |r| Ok((r.get(0)?,r.get(1)?))
    ).optional().map_err(err)?;
    if previous.as_ref().is_some_and(|(p, _)| *p == new_price) {
        return Ok(());
    }
    let change = PriceChange {
        changed_at: if observed_at.trim().is_empty() {
            now()
        } else {
            observed_at.to_owned()
        },
        old_price: previous.as_ref().map(|(p, _)| *p),
        old_price_text: previous.map(|(_, text)| text),
        new_price,
        new_price_text: raw.to_owned(),
    };
    insert_price(c, id, &change)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct BackupCollection {
    id: String,
    name: String,
    entry_ids: Vec<String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct BackupHistory {
    entry_id: String,
    changes: Vec<PriceChange>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct BackupDocument {
    version: u8,
    entries: Vec<Entry>,
    collections: Vec<BackupCollection>,
    price_history: Vec<BackupHistory>,
    #[serde(default)]
    saved_searches: Vec<SavedSearch>,
}

fn read_backup(path: &Path) -> Rp<BackupDocument> {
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
    // Directly deserialize the selected format rather than buffering an
    // untagged enum (a large gallery would otherwise be held twice).
    let first = loop {
        let buf = r.fill_buf().map_err(err)?;
        let skip = buf.iter().take_while(|b| b.is_ascii_whitespace()).count();
        let first = buf.get(skip).copied();
        r.consume(skip);
        if first.is_some() || skip == 0 {
            break first;
        }
    };
    let parse_err =
        |e| format!("Не удалось прочитать резервную копию: {e}. Исходный файл сохранён.");
    let mut doc = if first == Some(b'[') {
        BackupDocument {
            version: 6,
            entries: serde_json::from_reader(r).map_err(parse_err)?,
            collections: vec![],
            price_history: vec![],
            saved_searches: vec![],
        }
    } else {
        let doc: BackupDocument = serde_json::from_reader(r).map_err(parse_err)?;
        if !matches!(doc.version, 5 | 6) {
            return Err("Неподдерживаемая версия резервной копии.".into());
        }
        doc
    };
    let mut ids = HashSet::new();
    for entry in &mut doc.entries {
        if entry.id.is_empty() || !ids.insert(entry.id.clone()) {
            return Err(
                "В старом каталоге отсутствует или повторяется ID. Исходный файл не изменён."
                    .into(),
            );
        }
        entry.normalize_gallery();
        entry.normalize_extras()?;
        if entry.status.is_empty() {
            entry.status = "Новый".into()
        }
    }
    let mut folders = HashSet::new();
    let mut names = HashSet::new();
    for folder in &doc.collections {
        let (_, name_key) = collection_name(&folder.name)?;
        if folder.id.is_empty()
            || !folders.insert(folder.id.clone())
            || !names.insert(name_key)
            || folder.entry_ids.iter().any(|id| !ids.contains(id))
        {
            return Err("Некорректные данные подборок в резервной копии.".into());
        }
    }
    let mut history_ids = HashSet::new();
    for history in &doc.price_history {
        if !ids.contains(&history.entry_id) || !history_ids.insert(history.entry_id.clone()) {
            return Err("Некорректные ссылки истории цен.".into());
        }
        let mut previous: Option<(f64, &str)> = None;
        for change in &history.changes {
            if change.changed_at.trim().is_empty()
                || number(&change.new_price_text, true) != Some(change.new_price)
                || change.old_price != previous.map(|(p, _)| p)
                || change.old_price_text.as_deref() != previous.map(|(_, t)| t)
                || previous.is_some_and(|(p, _)| p == change.new_price)
            {
                return Err("Некорректная последовательность истории цен.".into());
            }
            previous = Some((change.new_price, change.new_price_text.as_str()));
        }
    }
    let (mut saved_ids, mut saved_names) = (HashSet::new(), HashSet::new());
    for saved in &doc.saved_searches {
        let (_, name_key) = saved_search_name(&saved.name)?;
        if saved.id.is_empty()
            || !saved_ids.insert(saved.id.clone())
            || !saved_names.insert(name_key)
        {
            return Err("Некорректные данные сохранённых поисков в копии.".into());
        }
        filters_json(&saved.filters)?;
    }
    Ok(doc)
}

fn read_legacy(path: &Path) -> Rp<Vec<Entry>> {
    let doc = read_backup(path)?;
    if !doc.collections.is_empty()
        || !doc.price_history.is_empty()
        || !doc.saved_searches.is_empty()
    {
        return Err("Для этой копии используйте функцию «Восстановить JSON».".into());
    }
    Ok(doc.entries)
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
        let v5: Option<String> = t
            .query_row("SELECT value FROM meta WHERE key='migration_v5'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        if v5.as_deref() != Some("complete") {
            let entries = {
                let mut st = t
                    .prepare("SELECT id,price,area,updated FROM entries")
                    .map_err(err)?;
                let rows = st
                    .query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                        ))
                    })
                    .map_err(err)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(err)?
            };
            for (id, price, area, updated) in entries {
                // Older versions accepted approximate/foreign prices as numbers.
                t.execute(
                    "UPDATE entries SET price_num=?,area_num=? WHERE id=?",
                    params![number(&price, true), area_number(&area), id],
                )
                .map_err(err)?;
                observe_price(&t, &id, &price, &updated)?;
            }
            t.execute("INSERT INTO meta(key,value) VALUES('migration_v5','complete') ON CONFLICT(key) DO UPDATE SET value=excluded.value", []).map_err(err)?;
        }
        let v6: Option<String> = t
            .query_row("SELECT value FROM meta WHERE key='migration_v6'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        if v6.as_deref() != Some("complete") {
            let links = {
                let mut st = t.prepare("SELECT id,link FROM entries").map_err(err)?;
                let rows = st
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                    .map_err(err)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(err)?
            };
            // Canonicalize link keys but never delete existing duplicates.
            for (id, link) in links {
                t.execute(
                    "UPDATE entries SET link_key=? WHERE id=?",
                    params![key(&link), id],
                )
                .map_err(err)?;
            }
            t.execute("INSERT INTO meta(key,value) VALUES('migration_v6','complete') ON CONFLICT(key) DO UPDATE SET value=excluded.value",[]).map_err(err)?;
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
        if !f.collection_id.is_empty() {
            clauses.push("EXISTS(SELECT 1 FROM collection_members WHERE entry_id=entries.id AND collection_id=?)".into());
            args.push(Value::Text(f.collection_id.clone()));
        }
        if !f.tag.trim().is_empty() {
            clauses.push(
                "EXISTS(SELECT 1 FROM entry_tags WHERE entry_id=entries.id AND tag_key=?)".into(),
            );
            args.push(Value::Text(f.tag.trim().to_lowercase()));
        }
        if !f.custom_name.trim().is_empty() || !f.custom_value.trim().is_empty() {
            let mut field =
                String::from("EXISTS(SELECT 1 FROM entry_custom_search WHERE entry_id=entries.id");
            if !f.custom_name.trim().is_empty() {
                field.push_str(" AND name_key=?");
                args.push(Value::Text(f.custom_name.trim().to_lowercase()));
            }
            if !f.custom_value.trim().is_empty() {
                field.push_str(" AND instr(value_key,?)>0");
                args.push(Value::Text(f.custom_value.trim().to_lowercase()));
            }
            field.push(')');
            clauses.push(field);
        }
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
                    if s.trim() == "0" {
                        Some(0.0)
                    } else if price {
                        number(s, true)
                    } else {
                        area_number(s)
                    }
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
            "SELECT id,title,complex,address,price,area,rooms,status,updated,link,(SELECT count(*) FROM photos WHERE entry_id=entries.id),price_num,area_num,COALESCE((SELECT tags_json FROM entry_extras WHERE entry_id=entries.id),'[]'),COALESCE((SELECT fields_json FROM entry_extras WHERE entry_id=entries.id),'[]') FROM entries WHERE {cond} ORDER BY updated DESC,id"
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
                    price_num: r.get(11)?,
                    area_num: r.get(12)?,
                    tags: json_col(r, 13)?,
                    custom_fields: json_col(r, 14)?,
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
        load_extras(&c, &mut e)?;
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
        let previous_key: Option<String> = t
            .query_row("SELECT link_key FROM entries WHERE id=?", [&e.id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        // Canonicalization may uncover existing duplicate rows during migration.
        // Leave those rows intact and editable while rejecting new collisions.
        if !k.is_empty() && previous_key.as_deref() != Some(k.as_str()) {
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
        observe_price(&t, &e.id, &e.price, &e.updated)?;
        t.commit().map_err(err)?;
        Ok(e)
    }
    /// Atomically add reviewed candidates; never overwrite existing records.
    /// Exact duplicates by canonical URL or explicit ID are harmless skips.
    pub fn bulk_save(&self, entries: Vec<Entry>) -> Rp<(usize, usize)> {
        if entries.len() > 10000 {
            return Err("За один раз можно добавить не более 10 000 объектов.".into());
        }
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let (mut added, mut skipped) = (0, 0);
        for mut e in entries {
            validate(&mut e)?;
            if e.id.is_empty() {
                e.id = uuid::Uuid::new_v4().to_string();
            }
            let k = key(&e.link);
            let exists: bool = t
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM entries WHERE id=? OR (?<>'' AND link_key=?))",
                    params![e.id, k, k],
                    |r| r.get(0),
                )
                .map_err(err)?;
            if exists {
                skipped += 1;
                continue;
            }
            e.updated = now();
            put(&t, &e)?;
            observe_price(&t, &e.id, &e.price, &e.updated)?;
            added += 1;
        }
        t.commit().map_err(err)?;
        Ok((added, skipped))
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
    pub fn list_collections(&self) -> Rp<Vec<Collection>> {
        let c = self.connect()?;
        let mut st = c.prepare("SELECT id,name,(SELECT count(*) FROM collection_members WHERE collection_id=collections.id) FROM collections ORDER BY name_key,id").map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok(Collection {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    count: r.get::<_, u32>(2)? as usize,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }
    pub fn create_collection(&self, name: &str) -> Rp<Collection> {
        let (name, name_key) = collection_name(name)?;
        let id = uuid::Uuid::new_v4().to_string();
        let c = self.connect()?;
        if c.execute(
            "INSERT OR IGNORE INTO collections(id,name,name_key) VALUES(?,?,?)",
            params![id, name, name_key],
        )
        .map_err(err)?
            == 0
        {
            return Err("Подборка с таким названием уже существует.".into());
        }
        Ok(Collection { id, name, count: 0 })
    }
    pub fn rename_collection(&self, id: &str, name: &str) -> Rp<()> {
        let (name, name_key) = collection_name(name)?;
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        check_collection(&t, id)?;
        if t.execute(
            "UPDATE OR IGNORE collections SET name=?,name_key=? WHERE id=?",
            params![name, name_key, id],
        )
        .map_err(err)?
            == 0
        {
            return Err("Подборка с таким названием уже существует.".into());
        }
        t.commit().map_err(err)?;
        Ok(())
    }
    pub fn delete_collection(&self, id: &str) -> Rp<()> {
        if self
            .connect()?
            .execute("DELETE FROM collections WHERE id=?", [id])
            .map_err(err)?
            == 0
        {
            return Err("Подборка уже удалена.".into());
        }
        Ok(())
    }
    pub fn add_to_collection(&self, id: &str, entry_ids: &[String]) -> Rp<usize> {
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        check_collection(&t, id)?;
        let mut count = 0;
        for entry in entry_ids {
            let exists: bool = t
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM entries WHERE id=?)",
                    [entry],
                    |r| r.get(0),
                )
                .map_err(err)?;
            if !exists {
                return Err("Один из объектов не найден; подборка не изменена.".into());
            }
            count += t
                .execute(
                    "INSERT OR IGNORE INTO collection_members(collection_id,entry_id) VALUES(?,?)",
                    params![id, entry],
                )
                .map_err(err)?;
        }
        t.commit().map_err(err)?;
        Ok(count)
    }
    pub fn remove_from_collection(&self, id: &str, entry_ids: &[String]) -> Rp<usize> {
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        check_collection(&t, id)?;
        let mut count = 0;
        for entry in entry_ids {
            count += t
                .execute(
                    "DELETE FROM collection_members WHERE collection_id=? AND entry_id=?",
                    params![id, entry],
                )
                .map_err(err)?;
        }
        t.commit().map_err(err)?;
        Ok(count)
    }
    pub fn price_history(&self, id: &str) -> Rp<Vec<PriceChange>> {
        let c = self.connect()?;
        price_changes(&c, id)
    }
    pub fn list_tags(&self) -> Rp<Vec<String>> {
        let c = self.connect()?;
        let mut st = c
            .prepare("SELECT MIN(tag) FROM entry_tags GROUP BY tag_key ORDER BY tag_key")
            .map_err(err)?;
        let rows = st.query_map([], |r| r.get(0)).map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }
    pub fn list_saved_searches(&self) -> Rp<Vec<SavedSearch>> {
        saved_searches(&self.connect()?)
    }
    pub fn create_saved_search(&self, name: &str, filters: &Filters) -> Rp<SavedSearch> {
        let (name, name_key) = saved_search_name(name)?;
        let json = filters_json(filters)?;
        let id = uuid::Uuid::new_v4().to_string();
        let c = self.connect()?;
        if c.execute(
            "INSERT OR IGNORE INTO saved_searches(id,name,name_key,filters_json) VALUES(?,?,?,?)",
            params![id, name, name_key, json],
        )
        .map_err(err)?
            == 0
        {
            return Err("Сохранённый поиск с таким названием уже существует.".into());
        }
        Ok(SavedSearch {
            id,
            name,
            filters: filters.clone(),
        })
    }
    pub fn rename_saved_search(&self, id: &str, name: &str) -> Rp<()> {
        let (name, name_key) = saved_search_name(name)?;
        let c = self.connect()?;
        if c.execute(
            "UPDATE OR IGNORE saved_searches SET name=?,name_key=? WHERE id=?",
            params![name, name_key, id],
        )
        .map_err(err)?
            == 0
        {
            return Err("Поиск не найден или такое название уже существует.".into());
        }
        Ok(())
    }
    pub fn delete_saved_search(&self, id: &str) -> Rp<()> {
        if self
            .connect()?
            .execute("DELETE FROM saved_searches WHERE id=?", [id])
            .map_err(err)?
            == 0
        {
            return Err("Сохранённый поиск уже удалён.".into());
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
        // A read transaction gives a consistent copy of objects, photos, memberships
        // and prices, even if another command saves a record during export.
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(err)?;
        let mut entries = {
            let mut st = t
                .prepare(&format!(
                    "SELECT {COLS} FROM entries ORDER BY updated DESC,id"
                ))
                .map_err(err)?;
            let result = st.query_map([], from_row).map_err(err)?;
            result.collect::<Result<Vec<_>, _>>().map_err(err)?
        };
        let mut price_history = Vec::new();
        for e in &mut entries {
            e.photos = gallery(&t, &e.id)?;
            load_extras(&t, e)?;
            let mut changes = price_changes(&t, &e.id)?;
            changes.reverse();
            if !changes.is_empty() {
                price_history.push(BackupHistory {
                    entry_id: e.id.clone(),
                    changes,
                });
            }
        }
        let mut collections = {
            let mut st = t
                .prepare("SELECT id,name FROM collections ORDER BY name_key,id")
                .map_err(err)?;
            let rows = st
                .query_map([], |r| {
                    Ok(BackupCollection {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        entry_ids: vec![],
                    })
                })
                .map_err(err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(err)?
        };
        for folder in &mut collections {
            let mut st = t.prepare("SELECT entry_id FROM collection_members WHERE collection_id=? ORDER BY entry_id").map_err(err)?;
            let rows = st.query_map([&folder.id], |r| r.get(0)).map_err(err)?;
            folder.entry_ids = rows.collect::<Result<Vec<String>, _>>().map_err(err)?;
        }
        let saved_searches = saved_searches(&t)?;
        t.commit().map_err(err)?;
        let count = entries.len();
        let doc = BackupDocument {
            version: 6,
            entries,
            collections,
            price_history,
            saved_searches,
        };
        // Do not allow the JSON export to replace the active SQLite database.
        if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
            let lower = n.to_ascii_lowercase();
            lower == DB || lower == format!("{DB}-wal") || lower == format!("{DB}-shm")
        }) {
            return Err("Нельзя перезаписать рабочую базу резервной копией JSON.".into());
        }
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Неверный путь.")?).map_err(err)?;
        {
            let mut w = BufWriter::new(tmp.as_file_mut());
            serde_json::to_writer(&mut w, &doc).map_err(err)?;
            use std::io::Write;
            w.flush().map_err(err)?;
        }
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist(path).map_err(err)?;
        Ok(count)
    }
    pub fn restore(&self, path: &Path) -> Rp<(usize, usize)> {
        let doc = read_backup(path)?;
        let mut c = self.connect()?;
        let t = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let history: HashMap<_, _> = doc
            .price_history
            .into_iter()
            .map(|h| (h.entry_id, h.changes))
            .collect();
        let mut added_ids = HashSet::new();
        let mut matching_ids = HashSet::new();
        let mut skipped = 0;
        for e in doc.entries {
            let k = key(&e.link);
            let existing: Option<(String,String)> = t.query_row(
                "SELECT id,link_key FROM entries WHERE id=? OR (?<>'' AND link_key=?) ORDER BY id=? DESC LIMIT 1",
                params![e.id,k,k,e.id], |r| Ok((r.get(0)?,r.get(1)?))
            ).optional().map_err(err)?;
            if let Some((id, existing_key)) = existing {
                // A matched URL alone is not enough to restore someone else's
                // historical metadata. Existing objects are never overwritten.
                if id == e.id && existing_key == k {
                    matching_ids.insert(e.id);
                }
                skipped += 1;
            } else {
                put(&t, &e)?;
                if let Some(changes) = history.get(&e.id) {
                    for change in changes {
                        insert_price(&t, &e.id, change)?;
                    }
                }
                if history.get(&e.id).is_none_or(|h| h.is_empty()) {
                    observe_price(&t, &e.id, &e.price, &e.updated)?;
                }
                added_ids.insert(e.id.clone());
                matching_ids.insert(e.id);
            }
        }
        for f in doc.collections {
            let (name, name_key) = collection_name(&f.name)?;
            let current: bool = t
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM collections WHERE id=?)",
                    [&f.id],
                    |r| r.get(0),
                )
                .map_err(err)?;
            let new = if !current {
                // An existing folder with the same name but distinct ID is
                // not silently merged into a different client's selection.
                if t.execute(
                    "INSERT OR IGNORE INTO collections(id,name,name_key) VALUES(?,?,?)",
                    params![f.id, name, name_key],
                )
                .map_err(err)?
                    == 0
                {
                    continue;
                }
                true
            } else {
                false
            };
            for entry in f.entry_ids {
                // New folders can reference unchanged original IDs; old folders
                // receive only restored objects, not arbitrary removed links.
                if added_ids.contains(&entry) || (new && matching_ids.contains(&entry)) {
                    t.execute("INSERT OR IGNORE INTO collection_members(collection_id,entry_id) VALUES(?,?)",params![f.id,entry]).map_err(err)?;
                }
            }
        }
        for saved in doc.saved_searches {
            let (name, name_key) = saved_search_name(&saved.name)?;
            let json = filters_json(&saved.filters)?;
            // Preserve all existing searches, including their current filters.
            t.execute("INSERT OR IGNORE INTO saved_searches(id,name,name_key,filters_json) VALUES(?,?,?,?)",params![saved.id,name,name_key,json]).map_err(err)?;
        }
        let added = added_ids.len();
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
            "Метки (JSON)",
            "Доп. поля (JSON)",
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
            let Some(mut e) = e else { continue };
            load_extras(&c, &mut e)?;
            let tags_json = serde_json::to_string(&e.tags).map_err(err)?;
            let custom_json = serde_json::to_string(&e.custom_fields).map_err(err)?;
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
                (14, &tags_json),
                (15, &custom_json),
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
            if let Some(n) = area_number(&e.area) {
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
    fn v4_migration_preserves_rows_and_tracks_only_known_price_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join(DB);
        {
            let c = Connection::open(&db_path).unwrap();
            let old_schema = SCHEMA
                .split("CREATE TABLE IF NOT EXISTS collections")
                .next()
                .unwrap();
            c.execute_batch(old_schema).unwrap();
            c.execute(
                "INSERT INTO meta(key,value) VALUES('migration_v3','complete')",
                [],
            )
            .unwrap();
            let mut original = demo();
            original.normalize_gallery();
            put_core(&c, &original).unwrap();
            let mut unknown = original.clone();
            unknown.id = "unknown-old".into();
            unknown.title = "Неизвестная цена".into();
            unknown.link.clear();
            unknown.price = "от 12 млн".into();
            put_core(&c, &unknown).unwrap();
            c.execute(
                "UPDATE entries SET price_num=12000000 WHERE id='unknown-old'",
                [],
            )
            .unwrap();
        }
        let s = Store::init(tmp.path().to_path_buf()).unwrap();
        assert_eq!(s.path(), db_path);
        assert_eq!(s.detail("legacy-1").unwrap().photos[0].data, "legacy-image");
        let known = s.price_history("legacy-1").unwrap();
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].old_price, None);
        assert_eq!(known[0].new_price, 9_500_000.0);
        assert_eq!(known[0].new_price_text, "9,5 млн");
        assert_eq!(known[0].changed_at, "2026-12-01T10:00:00Z");
        assert!(s.price_history("unknown-old").unwrap().is_empty());
        let row = s
            .list(&Filters {
                query: "Неизвестная".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .remove(0);
        assert_eq!(row.price_num, None);

        let mut e = s.detail("legacy-1").unwrap();
        for raw in ["9 500 000 ₽", "по запросу", "10 млн USD", "0", "9,5 млн"] {
            e.price = raw.into();
            e = s.save(e).unwrap();
            assert_eq!(s.price_history(&e.id).unwrap().len(), 1, "{raw}");
        }
        e.price = "9 800 000 руб.".into();
        e = s.save(e).unwrap();
        let recent = s.price_history(&e.id).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].old_price, Some(9_500_000.0));
        assert_eq!(recent[0].old_price_text.as_deref(), Some("9,5 млн"));
        assert_eq!(recent[0].new_price, 9_800_000.0);
        assert_eq!(recent[0].new_price_text, "9 800 000 руб.");
        e.price = "9,8 млн".into();
        e.notes = "другая заметка".into();
        s.save(e).unwrap();
        let reopened = Store::init(tmp.path().to_path_buf()).unwrap();
        assert_eq!(reopened.price_history("legacy-1").unwrap(), recent);
        assert_eq!(reopened.price_history("unknown-old").unwrap().len(), 0);
    }

    #[test]
    fn collections_are_many_to_many_with_safe_delete_and_filters() {
        let tmp = tempfile::tempdir().unwrap();
        let s = Store::init(tmp.path().to_path_buf()).unwrap();
        let a = s
            .save(Entry {
                title: "Северный".into(),
                price: "9 млн".into(),
                area: "37,5 м²".into(),
                status: "Новый".into(),
                ..Entry::default()
            })
            .unwrap();
        let b = s
            .save(Entry {
                title: "Южный".into(),
                price: "12 млн".into(),
                status: "Избранное".into(),
                ..Entry::default()
            })
            .unwrap();
        let one = s.create_collection(" Клиент 1 ").unwrap();
        let two = s.create_collection("Клиент 2").unwrap();
        assert_eq!(one.name, "Клиент 1");
        assert!(s.create_collection("КЛИЕНТ 1").is_err());
        assert!(s.rename_collection(&two.id, "Клиент 1").is_err());
        assert!(s.create_collection(" ").is_err());
        assert_eq!(
            s.add_to_collection(&one.id, &[a.id.clone(), b.id.clone(), a.id.clone()])
                .unwrap(),
            2
        );
        assert_eq!(s.add_to_collection(&two.id, &[a.id.clone()]).unwrap(), 1);
        assert_eq!(s.add_to_collection(&two.id, &[a.id.clone()]).unwrap(), 0);
        assert!(
            s.add_to_collection(&two.id, &[b.id.clone(), "missing".into()])
                .is_err()
        );
        let folders = s.list_collections().unwrap();
        assert_eq!(folders.iter().find(|f| f.id == one.id).unwrap().count, 2);
        assert_eq!(folders.iter().find(|f| f.id == two.id).unwrap().count, 1);
        let rows = s
            .list(&Filters {
                collection_id: one.id.clone(),
                query: "северный".into(),
                max_price: "10 млн".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, a.id);
        assert_eq!(rows[0].price_num, Some(9_000_000.0));
        assert_eq!(rows[0].area_num, Some(37.5));
        s.rename_collection(&two.id, "Изменено").unwrap();
        assert_eq!(
            s.remove_from_collection(&one.id, &[a.id.clone()]).unwrap(),
            1
        );
        assert_eq!(
            s.remove_from_collection(&one.id, &[a.id.clone()]).unwrap(),
            0
        );
        s.delete_collection(&one.id).unwrap();
        assert_eq!(s.list(&Filters::default()).unwrap().total, 2);
        assert_eq!(
            s.list(&Filters {
                collection_id: two.id.clone(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .len(),
            1
        );
        s.delete(&a.id).unwrap();
        let reopened = Store::init(tmp.path().to_path_buf()).unwrap();
        let folders = reopened.list_collections().unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "Изменено");
        assert_eq!(folders[0].count, 0);
        assert_eq!(reopened.list(&Filters::default()).unwrap().total, 1);
    }

    #[test]
    fn json_v5_roundtrip_restores_collections_history_and_legacy_arrays() {
        let src = tempfile::tempdir().unwrap();
        let s = Store::init(src.path().to_path_buf()).unwrap();
        let mut e = s
            .save(Entry {
                title: "Первый объект".into(),
                price: "9,5 млн".into(),
                status: "Новый".into(),
                ..Entry::default()
            })
            .unwrap();
        e.price = "10 млн".into();
        e = s.save(e).unwrap();
        let folder = s.create_collection("Подборка").unwrap();
        s.add_to_collection(&folder.id, &[e.id.clone()]).unwrap();
        let backup = src.path().join("v5.json");
        s.backup(&backup).unwrap();
        let dst = tempfile::tempdir().unwrap();
        let out = Store::init(dst.path().to_path_buf()).unwrap();
        assert_eq!(out.restore(&backup).unwrap(), (1, 0));
        assert_eq!(out.detail(&e.id).unwrap(), e);
        assert_eq!(
            out.list_collections().unwrap(),
            s.list_collections().unwrap()
        );
        assert_eq!(
            out.price_history(&e.id).unwrap(),
            s.price_history(&e.id).unwrap()
        );
        assert_eq!(out.restore(&backup).unwrap(), (0, 1));
        assert_eq!(out.price_history(&e.id).unwrap().len(), 2);
        // Keep live changes, including deliberate removal from a collection.
        out.remove_from_collection(&folder.id, &[e.id.clone()])
            .unwrap();
        let mut edited = out.detail(&e.id).unwrap();
        edited.price = "11 млн".into();
        out.save(edited).unwrap();
        assert_eq!(out.restore(&backup).unwrap(), (0, 1));
        assert_eq!(out.list_collections().unwrap()[0].count, 0);
        assert_eq!(out.price_history(&e.id).unwrap().len(), 3);
        out.delete(&e.id).unwrap();
        assert_eq!(out.restore(&backup).unwrap(), (1, 0));
        assert_eq!(out.list_collections().unwrap()[0].count, 1);
        assert_eq!(out.price_history(&e.id).unwrap().len(), 2);
        let legacy = src.path().join("legacy.json");
        fs::write(&legacy, serde_json::to_vec(&vec![demo()]).unwrap()).unwrap();
        assert_eq!(out.restore(&legacy).unwrap(), (1, 0));
        assert_eq!(
            out.price_history("legacy-1").unwrap()[0].new_price,
            9_500_000.0
        );
    }

    #[test]
    fn v5_migration_extras_filters_saved_searches_and_roundtrip() {
        let src = tempfile::tempdir().unwrap();
        let db_path = src.path().join(DB);
        {
            let c = Connection::open(&db_path).unwrap();
            let old_schema = SCHEMA
                .split("CREATE TABLE IF NOT EXISTS entry_extras")
                .next()
                .unwrap();
            c.execute_batch(old_schema).unwrap();
            c.execute("INSERT INTO meta(key,value) VALUES('migration_v3','complete'),('migration_v5','complete')",[]).unwrap();
            let mut original = demo();
            original.normalize_gallery();
            original.link = "https://example.invalid/listing?id=1&utm_source=old".into();
            put_core(&c, &original).unwrap();
            c.execute(
                "UPDATE entries SET link_key=? WHERE id=?",
                params![original.link, original.id],
            )
            .unwrap();
            observe_price(&c, &original.id, &original.price, &original.updated).unwrap();
        }
        let s = Store::init(src.path().to_path_buf()).unwrap();
        let mut e = s.detail("legacy-1").unwrap();
        assert!(e.tags.is_empty());
        assert!(e.custom_fields.is_empty());
        assert_eq!(s.price_history(&e.id).unwrap().len(), 1);
        assert_eq!(e.photos[0].data, "legacy-image");
        let tracked = Entry {
            title: "Дубликат".into(),
            link: "https://example.invalid/listing?id=1".into(),
            status: "Новый".into(),
            ..Entry::default()
        };
        assert!(s.save(tracked).is_err());
        e.tags = vec![" Центр ".into(), "ЦЕНТР".into(), "Тихий двор".into()];
        e.custom_fields = vec![
            CustomField {
                name: " Этаж ".into(),
                value: "Высокий".into(),
            },
            CustomField {
                name: "Ремонт".into(),
                value: "Без отделки".into(),
            },
        ];
        e = s.save(e).unwrap();
        assert_eq!(e.tags, vec!["Центр", "Тихий двор"]);
        assert_eq!(s.detail(&e.id).unwrap(), e);
        let rows = s
            .list(&Filters {
                query: "тиХИЙ ЭТАЖ ОТДЕЛКИ".into(),
                tag: "цЕНТР".into(),
                custom_name: "ЭТАЖ".into(),
                custom_value: "вЫСОК".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].tags, e.tags);
        assert_eq!(rows[0].custom_fields, e.custom_fields);
        assert!(
            s.list(&Filters {
                tag: "цент".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .is_empty()
        );
        assert!(
            s.list(&Filters {
                custom_name: "Этаж".into(),
                custom_value: "отделки".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .is_empty()
        );
        assert_eq!(s.list_tags().unwrap().len(), 2);
        let folder = s.create_collection("Покупатель").unwrap();
        s.add_to_collection(&folder.id, &[e.id.clone()]).unwrap();
        let filters = Filters {
            query: "Северный".into(),
            collection_id: folder.id.clone(),
            tag: "Центр".into(),
            custom_name: "Этаж".into(),
            custom_value: "Высокий".into(),
            min_price: "8 млн".into(),
            ..Filters::default()
        };
        let saved = s.create_saved_search(" Мой поиск ", &filters).unwrap();
        assert_eq!(saved.name, "Мой поиск");
        assert!(
            s.create_saved_search("МОЙ ПОИСК", &Filters::default())
                .is_err()
        );
        s.rename_saved_search(&saved.id, "Переименовано").unwrap();
        let list = s.list_saved_searches().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].filters, filters);
        assert_eq!(s.list(&list[0].filters).unwrap().rows.len(), 1);
        let reopened = Store::init(src.path().to_path_buf()).unwrap();
        assert_eq!(reopened.list_saved_searches().unwrap(), list);
        let backup = src.path().join("v6.json");
        s.backup(&backup).unwrap();
        let dst = tempfile::tempdir().unwrap();
        let out = Store::init(dst.path().to_path_buf()).unwrap();
        assert_eq!(out.restore(&backup).unwrap(), (1, 0));
        assert_eq!(out.detail(&e.id).unwrap(), e);
        assert_eq!(out.list_saved_searches().unwrap(), list);
        assert_eq!(out.list(&filters).unwrap().rows.len(), 1);
        assert_eq!(
            out.price_history(&e.id).unwrap(),
            s.price_history(&e.id).unwrap()
        );
        out.rename_saved_search(&saved.id, "Локальная версия")
            .unwrap();
        let mut edited = out.detail(&e.id).unwrap();
        edited.tags.clear();
        edited.custom_fields.clear();
        out.save(edited).unwrap();
        assert!(out.list_tags().unwrap().is_empty());
        assert!(out.list(&filters).unwrap().rows.is_empty());
        assert_eq!(out.restore(&backup).unwrap(), (0, 1));
        assert_eq!(
            out.list_saved_searches().unwrap()[0].name,
            "Локальная версия"
        );
        assert!(out.detail(&e.id).unwrap().tags.is_empty());
        out.delete_saved_search(&saved.id).unwrap();
        assert!(out.list_saved_searches().unwrap().is_empty());

        // Older object-form v5 backups, as well as arrays, remain supported.
        let old_json = src.path().join("old-v5.json");
        let old_doc = serde_json::json!({"version":5,"entries":[{"Id":"v5-only","Title":"Старая","Status":"Новый","Price":"8 млн"}],"collections":[],"price_history":[]});
        fs::write(&old_json, serde_json::to_vec(&old_doc).unwrap()).unwrap();
        assert_eq!(out.restore(&old_json).unwrap(), (1, 0));
        assert!(out.detail("v5-only").unwrap().tags.is_empty());
        assert_eq!(
            out.price_history("v5-only").unwrap()[0].new_price,
            8_000_000.0
        );
    }

    #[test]
    fn bulk_add_is_atomic_canonical_and_never_overwrites() {
        let tmp = tempfile::tempdir().unwrap();
        let s = Store::init(tmp.path().to_path_buf()).unwrap();
        let candidate = |title: &str, link: &str| Entry {
            title: title.into(),
            link: link.into(),
            status: "Новый".into(),
            price: "9 млн".into(),
            ..Entry::default()
        };
        let original = s
            .save(candidate(
                "Оригинал",
                "https://example.invalid/listing?id=1&region=moscow",
            ))
            .unwrap();
        let mut same_id = candidate("Не заменять", "https://example.invalid/id-other");
        same_id.id = original.id.clone();
        let list = vec![
            candidate(
                "UTM",
                "https://example.invalid/listing?id=1&region=moscow&utm_source=test",
            ),
            same_id,
            candidate(
                "Другой",
                "https://example.invalid/listing?id=2&region=moscow",
            ),
            candidate(
                "Дубль пакета",
                "https://example.invalid/listing?id=2&region=moscow&utm_medium=cpc",
            ),
            candidate(
                "Разный регион",
                "https://example.invalid/listing?id=1&region=tula",
            ),
            candidate("SPA 1", "https://example.invalid/#/property/7"),
            candidate("SPA 2", "https://example.invalid/#/property/8"),
        ];
        assert_eq!(s.bulk_save(list).unwrap(), (4, 3));
        assert_eq!(s.list(&Filters::default()).unwrap().total, 5);
        assert_eq!(s.detail(&original.id).unwrap(), original);
        let before = s.list(&Filters::default()).unwrap().total;
        assert!(
            s.bulk_save(vec![
                candidate("Валидный", "https://example.invalid/new"),
                candidate("", "https://example.invalid/bad")
            ])
            .is_err()
        );
        assert_eq!(s.list(&Filters::default()).unwrap().total, before);
        assert!(
            s.list(&Filters {
                query: "Валидный".into(),
                ..Filters::default()
            })
            .unwrap()
            .rows
            .is_empty()
        );
    }
    #[test]
    fn preexisting_tracking_duplicates_are_preserved_and_editable() {
        let tmp = tempfile::tempdir().unwrap();
        {
            let c = Connection::open(tmp.path().join(DB)).unwrap();
            let old_schema = SCHEMA
                .split("CREATE TABLE IF NOT EXISTS entry_extras")
                .next()
                .unwrap();
            c.execute_batch(old_schema).unwrap();
            c.execute("INSERT INTO meta(key,value) VALUES('migration_v3','complete'),('migration_v5','complete')",[]).unwrap();
            for (id, utm) in [("first", "a"), ("second", "b")] {
                let e = Entry {
                    id: id.into(),
                    title: id.into(),
                    link: format!("https://example.invalid/listing?id=3&utm_source={utm}"),
                    status: "Новый".into(),
                    ..Entry::default()
                };
                put_core(&c, &e).unwrap();
                c.execute(
                    "UPDATE entries SET link_key=? WHERE id=?",
                    params![e.link, e.id],
                )
                .unwrap();
            }
        }
        let s = Store::init(tmp.path().to_path_buf()).unwrap();
        assert_eq!(s.list(&Filters::default()).unwrap().total, 2);
        let mut e = s.detail("first").unwrap();
        e.notes = "Заметка".into();
        assert_eq!(s.save(e).unwrap().notes, "Заметка");
        assert_eq!(
            s.bulk_save(vec![Entry {
                title: "Новый дубль".into(),
                link: "https://example.invalid/listing?id=3".into(),
                status: "Новый".into(),
                ..Entry::default()
            }])
            .unwrap(),
            (0, 1)
        );
        assert_eq!(s.list(&Filters::default()).unwrap().total, 2);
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
