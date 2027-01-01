//! Bulk import is a bounded, local preview only. Nothing here writes to the catalog.
use crate::model::{
    CustomField, Entry, Rp, area_number, checked_url, err, key, number, valid_checked_at,
    valid_coords, valid_date, validate,
};
use calamine::{DataRef, Reader, SheetType, Xlsx};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{self, Cursor, Read},
    path::Path,
};

const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_UNCOMPRESSED: u64 = 64 * 1024 * 1024;
const MAX_ROWS: usize = 2000;
const MAX_COLS: usize = 64;
const MAX_CELL: usize = 128 * 1024;
const MAX_TEXT: usize = 12 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct Preview {
    pub rows: Vec<PreviewRow>,
    pub total: usize,
    pub valid: usize,
    pub invalid: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PreviewRow {
    pub row: usize,
    pub entry: Option<Entry>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Default)]
struct Cell {
    text: String,
    problem: Option<&'static str>,
}

impl Cell {
    fn text(s: &str) -> Rp<Self> {
        if s.len() > MAX_CELL {
            return Err("Слишком длинная ячейка. Разделите или сократите данные.".into());
        }
        Ok(Self {
            text: s.trim().to_owned(),
            problem: None,
        })
    }

    fn problem(s: &'static str) -> Self {
        Self {
            text: String::new(),
            problem: Some(s),
        }
    }

    fn blank(&self) -> bool {
        self.text.is_empty() && self.problem.is_none()
    }
}

#[derive(Debug)]
struct Row {
    /// 1-based worksheet row / physical CSV line where a record starts.
    number: usize,
    cells: Vec<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Field {
    Title,
    Complex,
    Address,
    Price,
    PriceNumeric,
    Area,
    AreaNumeric,
    Rooms,
    Status,
    Link,
    Notes,
    Description,
    Tags,
    TagsJson,
    CustomFields,
    Latitude,
    Longitude,
    Availability,
    CheckedAt,
    ReminderAt,
}

fn alias(s: &str) -> Option<Field> {
    let n: String = s
        .to_lowercase()
        .replace('ё', "е")
        .replace('²', "2")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(match n.as_str() {
        "объект"
        | "название"
        | "название объекта"
        | "наименование"
        | "заголовок"
        | "title"
        | "name"
        | "object"
        | "property"
        | "property name"
        | "property title"
        | "listing"
        | "listing title"
        | "listing name"
        | "propertyname"
        | "propertytitle"
        | "listingtitle"
        | "listingname" => Field::Title,
        "жк"
        | "жилой комплекс"
        | "комплекс"
        | "complex"
        | "residential complex"
        | "apartment complex"
        | "project"
        | "project name"
        | "projectname"
        | "residentialcomplex" => Field::Complex,
        "адрес"
        | "адрес объекта"
        | "местоположение"
        | "location"
        | "address"
        | "property address" => Field::Address,
        "цена"
        | "стоимость"
        | "цена исходная"
        | "стоимость исходная"
        | "цена руб"
        | "цена рублей"
        | "цена рублях"
        | "price"
        | "price original"
        | "original price"
        | "price raw"
        | "raw price"
        | "price rub"
        | "cost"
        | "priceoriginal"
        | "priceraw"
        | "pricerub" => Field::Price,
        "цена число"
        | "цена руб число"
        | "цена числом"
        | "стоимость число"
        | "price numeric"
        | "price number"
        | "numeric price"
        | "price num"
        | "price rub numeric"
        | "price rub number"
        | "pricenumeric"
        | "pricenum"
        | "pricenumber" => Field::PriceNumeric,
        "площадь"
        | "общая площадь"
        | "площадь исходная"
        | "площадь м2"
        | "площадь кв м"
        | "area"
        | "total area"
        | "floor area"
        | "area original"
        | "original area"
        | "area raw"
        | "raw area"
        | "area m2"
        | "area sqm"
        | "totalarea"
        | "floorarea"
        | "areaoriginal"
        | "arearaw" => Field::Area,
        "площадь число"
        | "площадь м2 число"
        | "площадь кв м число"
        | "area numeric"
        | "area number"
        | "numeric area"
        | "area num"
        | "area m2 number"
        | "area m2 numeric"
        | "areanumeric"
        | "areanum"
        | "areanumber" => Field::AreaNumeric,
        "комнаты"
        | "комнат"
        | "количество комнат"
        | "кол во комнат"
        | "комнатность"
        | "rooms"
        | "room count"
        | "number of rooms"
        | "numberofrooms"
        | "roomcount" => Field::Rooms,
        "статус" | "status" => Field::Status,
        "ссылка" | "ссылка на объявление" | "url" | "link" | "listing url" | "listing link" => {
            Field::Link
        }
        "заметки" | "заметка" | "комментарий" | "комментарии" | "notes" | "note" | "comments" => {
            Field::Notes
        }
        "описание" | "описание объекта" | "description" => {
            Field::Description
        }
        "метки" | "теги" | "tags" => Field::Tags,
        "метки json" | "теги json" | "tags json" | "tagsjson" => Field::TagsJson,
        "доп поля json"
        | "дополнительные поля json"
        | "custom fields json"
        | "доп поля"
        | "дополнительные поля"
        | "custom fields"
        | "customfields"
        | "customfieldsjson" => Field::CustomFields,
        "широта" | "latitude" | "lat" => Field::Latitude,
        "долгота" | "longitude" | "lon" | "lng" => Field::Longitude,
        "доступность" | "статус доступности" | "availability" | "availability status" => {
            Field::Availability
        }
        "дата проверки"
        | "проверено"
        | "последняя проверка"
        | "checkedat"
        | "checked at"
        | "check date"
        | "checked date"
        | "last check"
        | "last checked" => Field::CheckedAt,
        "напоминание"
        | "дата напоминания"
        | "reminderat"
        | "reminder at"
        | "reminder date"
        | "reminder" => Field::ReminderAt,
        _ => return None,
    })
}

fn label(f: Field) -> &'static str {
    match f {
        Field::Title => "Объект",
        Field::Complex => "ЖК",
        Field::Address => "Адрес",
        Field::Price => "Цена",
        Field::PriceNumeric => "Цена (число)",
        Field::Area => "Площадь",
        Field::AreaNumeric => "Площадь (число)",
        Field::Rooms => "Комнаты",
        Field::Status => "Статус",
        Field::Link => "Ссылка",
        Field::Notes => "Заметки",
        Field::Description => "Описание",
        Field::Tags | Field::TagsJson => "Метки",
        Field::CustomFields => "Доп. поля",
        Field::Latitude => "Широта",
        Field::Longitude => "Долгота",
        Field::Availability => "Доступность",
        Field::CheckedAt => "Дата проверки",
        Field::ReminderAt => "Напоминание",
    }
}

fn add_row(dst: &mut Vec<Row>, row: Row, bytes: &mut usize) -> Rp<()> {
    if row.cells.iter().all(Cell::blank) {
        return Ok(());
    }
    if row.cells.len() > MAX_COLS || dst.len() >= MAX_ROWS + 1 {
        return Err(format!(
            "Максимум {MAX_ROWS} строк данных и {MAX_COLS} столбца. Разделите файл."
        ));
    }
    for cell in &row.cells {
        if cell.text.len() > MAX_CELL {
            return Err(format!(
                "Строка {} содержит слишком длинную ячейку.",
                row.number
            ));
        }
        *bytes += cell.text.len();
        if *bytes > MAX_TEXT {
            return Err("Слишком много текстовых данных. Разделите файл.".into());
        }
    }
    dst.push(row);
    Ok(())
}

pub fn read(path: &Path) -> Rp<Preview> {
    let extension = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "xlsx" | "csv" | "tsv") {
        return Err("Выберите XLSX, CSV или TSV (UTF-8).".into());
    }
    let file = File::open(path).map_err(err)?;
    if file.metadata().map_err(err)?.len() > MAX_FILE {
        return Err("Файл больше 16 МБ. Разделите его.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("Файл больше 16 МБ. Разделите его.".into());
    }
    let (rows, warnings) = if extension == "xlsx" {
        xlsx_rows(&bytes)?
    } else {
        csv_rows(&bytes)?
    };
    preview(rows, warnings)
}

fn csv_reader(input: &[u8], delimiter: u8) -> csv::Reader<&[u8]> {
    csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(input)
}

/// csv's fast parser is intentionally lenient about broken quotes. Reject them before
/// conversion so a missing closing quote cannot swallow subsequent property rows.
fn csv_quotes(input: &[u8], delimiter: u8) -> bool {
    enum State {
        Start,
        Bare,
        Quoted,
        Closed,
    }
    let mut state = State::Start;
    for &b in input {
        state = match state {
            State::Start => match b {
                b'"' => State::Quoted,
                b'\n' | b'\r' => State::Start,
                x if x == delimiter => State::Start,
                _ => State::Bare,
            },
            State::Bare => match b {
                b'"' => return false,
                b'\n' | b'\r' => State::Start,
                x if x == delimiter => State::Start,
                _ => State::Bare,
            },
            State::Quoted => {
                if b == b'"' {
                    State::Closed
                } else {
                    State::Quoted
                }
            }
            State::Closed => match b {
                b'"' => State::Quoted,
                b'\n' | b'\r' => State::Start,
                x if x == delimiter => State::Start,
                _ => return false,
            },
        };
    }
    !matches!(state, State::Quoted)
}

/// csv may stop a CRLF record at CR, leaving the trailing LF (and any blank
/// lines) to the next read. Its logical position.line() can therefore lag by
/// one. Count physical line terminators via byte positions, coalescing CRLF.
/// Scanning is monotonic O(file size) and needs no per-line allocation.
fn csv_source_line(data: &[u8], pos: usize, scanned: &mut usize, line: &mut usize) -> usize {
    let mut start = pos.min(data.len());
    while matches!(data.get(start), Some(b'\r' | b'\n')) {
        start += 1;
    }
    while *scanned < start {
        match data[*scanned] {
            b'\r' => {
                *line += 1;
                if data.get(*scanned + 1) == Some(&b'\n') && *scanned + 1 < start {
                    *scanned += 1;
                }
            }
            b'\n' => *line += 1,
            _ => {}
        }
        *scanned += 1;
    }
    *line
}

fn csv_rows(input: &[u8]) -> Rp<(Vec<Row>, Vec<String>)> {
    let input = input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input);
    std::str::from_utf8(input).map_err(|_| {
        "CSV должен быть в кодировке UTF-8. Сохраните файл как CSV UTF-8.".to_string()
    })?;
    let mut offset = 0usize;
    let mut declared = None;
    let mut data = input;
    if input.len() >= 5
        && input[..4].eq_ignore_ascii_case(b"sep=")
        && [b';', b',', b'\t'].contains(&input[4])
    {
        if let Some(end) = input.iter().position(|b| *b == b'\n') {
            if end == 5 || end == 6 && input[5] == b'\r' {
                declared = Some(input[4]);
                data = &input[end + 1..];
                offset = 1;
            }
        }
    }
    let mut best: Option<(usize, usize, u8)> = None;
    for delimiter in [b',', b';', b'\t'] {
        if declared.is_some_and(|d| d != delimiter) || !csv_quotes(data, delimiter) {
            continue;
        }
        let mut reader = csv_reader(data, delimiter);
        let header = reader
            .records()
            .filter_map(Result::ok)
            .find(|r| r.iter().any(|x| !x.trim().is_empty()));
        if let Some(header) = header {
            let fields: HashSet<_> = header.iter().filter_map(alias).collect();
            // The chosen separator must produce an explicit title header, not just
            // split random commas inside addresses or prices.
            if !header.iter().any(|s| alias(s) == Some(Field::Title)) {
                continue;
            }
            let score = (fields.len(), header.len());
            if best.is_none_or(|(a, b, _)| score > (a, b)) {
                best = Some((score.0, score.1, delimiter));
            }
        }
    }
    let (_, _, delimiter) = best.ok_or("Не удалось распознать заголовок CSV. Проверьте разделитель, парные кавычки и столбец «Объект»/Title.")?;
    let mut rows = Vec::new();
    let mut total_bytes = 0usize;
    let mut reader = csv_reader(data, delimiter);
    let mut scanned = 0usize;
    let mut line = 1 + offset;
    for rec in reader.records() {
        let rec = rec.map_err(|e| format!("Ошибка CSV: {e}"))?;
        let byte = rec
            .position()
            .ok_or("Не удалось определить позицию строки CSV.")?
            .byte() as usize;
        let rownum = csv_source_line(data, byte, &mut scanned, &mut line);
        if rec.len() > MAX_COLS {
            return Err(format!("Строка {rownum}: максимум {MAX_COLS} столбца."));
        }
        let row = Row {
            number: rownum,
            cells: rec
                .iter()
                .map(|s| {
                    // In CSV there is no distinct formula cell type. Do not copy
                    // formula-looking expressions; literal strings in XLSX are safe.
                    if s.trim_start().starts_with('=') {
                        Ok(Cell::problem("формула пропущена"))
                    } else {
                        Cell::text(s)
                    }
                })
                .collect::<Rp<Vec<Cell>>>()?,
        };
        add_row(&mut rows, row, &mut total_bytes)?;
    }
    Ok((rows, Vec::new()))
}

/// Inspect every ZIP member without extraction; enforce actual streamed decompression
/// bounds as well as advertised sizes before calamine reads workbook XML.
fn preflight_xlsx(bytes: &[u8]) -> Rp<bool> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Некорректный XLSX: {e}"))?;
    if zip.len() > 512 {
        return Err("Слишком сложная структура XLSX. Сохраните таблицу отдельной книгой.".into());
    }
    let mut total = 0u64;
    let mut external = false;
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(err)?;
        external |= file
            .name()
            .map_err(err)?
            .to_ascii_lowercase()
            .starts_with("xl/externallinks/");
        let advertised = file.size();
        if advertised > MAX_UNCOMPRESSED - total {
            return Err("Распакованный XLSX превышает 64 МБ. Разделите книгу.".into());
        }
        let size = io::copy(
            &mut file.take(MAX_UNCOMPRESSED - total + 1),
            &mut io::sink(),
        )
        .map_err(err)?;
        if size != advertised || size > MAX_UNCOMPRESSED - total {
            return Err("Недопустимый размер данных XLSX.".into());
        }
        total += size;
    }
    Ok(external)
}

fn xlsx_rows(bytes: &[u8]) -> Rp<(Vec<Row>, Vec<String>)> {
    let external = preflight_xlsx(bytes)?;
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|e| format!("Ошибка чтения XLSX: {e}"))?;
    let sheets: Vec<_> = book
        .sheets_metadata()
        .iter()
        .filter(|s| s.typ == SheetType::WorkSheet)
        .collect();
    let sheet = sheets
        .first()
        .ok_or("В книге нет листа с данными.")?
        .name
        .clone();
    let mut warnings = vec![format!("Читается первый лист XLSX: {sheet}.")];
    if sheets.len() > 1 {
        warnings.push("Остальные листы не импортируются.".into());
    }
    if external {
        warnings.push("Внешние связи книги не открываются и не обновляются.".into());
    }
    let mut reader = book.worksheet_cells_reader(&sheet).map_err(err)?;
    let mut rows = Vec::new();
    let mut total_bytes = 0usize;
    let mut pending = Row {
        number: 0,
        cells: Vec::new(),
    };
    let mut count = 0usize;
    while let Some(c) = reader.next_cell_with_formula_metadata().map_err(err)? {
        count += 1;
        if count > (MAX_ROWS + 1) * MAX_COLS * 4 {
            return Err("Слишком много ячеек в XLSX. Разделите книгу.".into());
        }
        let cell = if c.formula.is_some() {
            Cell::problem("формула пропущена")
        } else {
            match c.value {
                DataRef::Empty => continue,
                DataRef::String(s) => Cell::text(&s)?,
                DataRef::SharedString(s) => Cell::text(s)?,
                DataRef::Int(n) => Cell::text(&n.to_string())?,
                DataRef::Float(n) if n.is_finite() => Cell::text(&n.to_string())?,
                DataRef::DateTimeIso(s) => Cell::text(&s)?,
                DataRef::DateTime(d)
                    if d.is_datetime() && (0.0..2_958_466.0).contains(&d.as_f64()) =>
                {
                    let (year, month, day, h, m, sec, ms) = d.to_ymd_hms_milli();
                    let date = format!("{year:04}-{month:02}-{day:02}");
                    if h != 0 || m != 0 || sec != 0 || ms != 0 {
                        // Excel dates have no timezone; never mislabel a timestamp as UTC.
                        Cell::problem(
                            "дата Excel содержит время без часового пояса; укажите дату либо ISO-время с часовым поясом",
                        )
                    } else if valid_date(&date) {
                        Cell::text(&date)?
                    } else {
                        Cell::problem("недопустимая дата Excel")
                    }
                }
                _ => Cell::problem("тип значения не поддерживается"),
            }
        };
        if cell.blank() {
            continue;
        }
        let (r, col) = (c.pos.0 as usize + 1, c.pos.1 as usize);
        if col >= MAX_COLS {
            return Err(format!("Строка {r}: максимум {MAX_COLS} столбца."));
        }
        if pending.number != r {
            if pending.number > r {
                return Err("Некорректный порядок строк XLSX.".into());
            }
            add_row(&mut rows, pending, &mut total_bytes)?;
            pending = Row {
                number: r,
                cells: Vec::new(),
            };
        }
        if pending.cells.len() <= col {
            pending.cells.resize_with(col + 1, Cell::default);
        }
        if !pending.cells[col].blank() {
            return Err(format!("Повторная ячейка в строке {r}."));
        }
        pending.cells[col] = cell;
    }
    add_row(&mut rows, pending, &mut total_bytes)?;
    Ok((rows, warnings))
}

fn status(s: &str) -> Option<&'static str> {
    Some(match s.trim().to_lowercase().as_str() {
        "" | "новый" | "новые" | "new" => "Новый",
        "рассматриваю" | "рассматривается" | "considering" | "review" | "in review" => {
            "Рассматриваю"
        }
        "избранное" | "favorite" | "favourite" => "Избранное",
        "архив" | "archive" | "archived" => "Архив",
        _ => return None,
    })
}

fn availability(s: &str) -> Option<&'static str> {
    Some(match s.trim().to_lowercase().as_str() {
        "" | "unknown" | "неизвестно" | "не проверено" | "не проверен" | "неизвестен" => {
            "unknown"
        }
        "available"
        | "доступен"
        | "доступно"
        | "доступна"
        | "в наличии"
        | "есть в наличии"
        | "актуален"
        | "актуально" => "available",
        "unavailable"
        | "недоступен"
        | "недоступно"
        | "недоступна"
        | "нет в наличии"
        | "снят"
        | "снято"
        | "продан"
        | "продано"
        | "sold" => "unavailable",
        "reserved"
        | "в брони"
        | "забронирован"
        | "забронировано"
        | "бронь"
        | "резерв"
        | "в резерве" => "reserved",
        _ => return None,
    })
}

fn coordinates(lat: &str, lon: &str) -> Rp<(Option<f64>, Option<f64>)> {
    if lat.is_empty() && lon.is_empty() {
        return Ok((None, None));
    }
    let parse = |s: &str| s.trim().replace(',', ".").parse::<f64>().ok();
    match (parse(lat), parse(lon)) {
        (Some(lat), Some(lon)) if valid_coords(lat, lon) => Ok((Some(lat), Some(lon))),
        _ => Err(
            "Укажите обе корректные координаты: широта от -90 до 90, долгота от -180 до 180."
                .into(),
        ),
    }
}

fn date_field(s: &str, checked: bool) -> Rp<String> {
    let v = s.trim();
    if v.is_empty() {
        return Ok(String::new());
    }
    // ISO exported by the application is round-tripped exactly. The common
    // unambiguous Russian DD.MM.YYYY also converts to ISO, without timezone guesses.
    let mut iso = v.to_owned();
    let b = v.as_bytes();
    if b.len() == 10
        && b[2] == b'.'
        && b[5] == b'.'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 2 || i == 5 || c.is_ascii_digit())
    {
        iso = format!("{}-{}-{}", &v[6..10], &v[3..5], &v[0..2]);
    }
    if (checked && valid_checked_at(&iso)) || (!checked && valid_date(&iso)) {
        Ok(iso)
    } else if checked {
        Err("Дата проверки: укажите ГГГГ-ММ-ДД или ISO-время с часовым поясом.".into())
    } else {
        Err("Напоминание: укажите корректную дату ГГГГ-ММ-ДД.".into())
    }
}

fn measurement(raw: &str, numeric: &str, price: bool, warnings: &mut Vec<String>) -> String {
    let parse = |s: &str| {
        if price {
            number(s, true)
        } else {
            area_number(s)
        }
    };
    let label = if price { "Цена" } else { "Площадь" };
    if !raw.is_empty() {
        if !numeric.is_empty() {
            match (parse(raw), parse(numeric)) {
                (Some(a), Some(b)) if (a - b).abs() <= 0.01 => {}
                _ => warnings.push(format!(
                    "{label}: исходное и числовое значения расходятся; сохранено исходное."
                )),
            }
        } else if parse(raw).is_none() {
            warnings.push(format!(
                "{label}: исходный текст сохранён без числового значения."
            ));
        }
        raw.to_owned()
    } else if !numeric.is_empty() && parse(numeric).is_some() {
        numeric.to_owned()
    } else {
        if !numeric.is_empty() {
            warnings.push(format!(
                "{label}: некорректное числовое значение пропущено."
            ));
        }
        String::new()
    }
}

fn preview(mut raw: Vec<Row>, mut warnings: Vec<String>) -> Rp<Preview> {
    if raw.is_empty() {
        return Err("Файл не содержит заголовков и данных.".into());
    }
    let headings = raw.remove(0);
    let mut fields = BTreeMap::<Field, usize>::new();
    let mut ignored = 0usize;
    for (col, h) in headings.cells.iter().enumerate() {
        if let Some(f) = alias(&h.text) {
            if fields.insert(f, col).is_some() {
                return Err(format!(
                    "Столбец «{}» указан дважды. Оставьте один.",
                    label(f)
                ));
            }
        } else if !h.blank() {
            ignored += 1;
        }
    }
    if !fields.contains_key(&Field::Title) {
        return Err(
            "В первой непустой строке должен быть столбец «Объект», «Название» или Title.".into(),
        );
    }
    if ignored > 0 {
        warnings.push(format!("Неизвестных или служебных столбцов пропущено: {ignored}. Фото и дата обновления не импортируются."));
    }
    let mut total_valid = 0usize;
    let mut seen = HashSet::new();
    let mut rows = Vec::with_capacity(raw.len());
    for r in raw {
        let get = |f: Field| {
            fields
                .get(&f)
                .and_then(|i| r.cells.get(*i))
                .map(|c| c.text.as_str())
                .unwrap_or("")
        };
        let mut item = PreviewRow {
            row: r.number,
            entry: None,
            warnings: Vec::new(),
            errors: Vec::new(),
        };
        for (&f, &i) in &fields {
            if let Some(problem) = r.cells.get(i).and_then(|x| x.problem) {
                if matches!(
                    f,
                    Field::Latitude
                        | Field::Longitude
                        | Field::Availability
                        | Field::CheckedAt
                        | Field::ReminderAt
                ) && problem != "формула пропущена"
                {
                    item.errors.push(format!("{}: {problem}.", label(f)));
                } else {
                    item.warnings.push(format!("{}: {problem}.", label(f)));
                }
            }
        }
        if get(Field::Title).trim().is_empty() {
            item.errors.push("Нет названия объекта.".into());
        }
        if !get(Field::Link).is_empty() && checked_url(get(Field::Link)).is_err() {
            item.errors
                .push("Неверная ссылка: ожидается HTTP/HTTPS без логина и пароля.".into());
        }
        let status = status(get(Field::Status)).unwrap_or_else(|| {
            item.warnings
                .push("Неизвестный статус заменён на «Новый».".into());
            "Новый"
        });
        let price = measurement(
            get(Field::Price),
            get(Field::PriceNumeric),
            true,
            &mut item.warnings,
        );
        let area = measurement(
            get(Field::Area),
            get(Field::AreaNumeric),
            false,
            &mut item.warnings,
        );
        let mut tags = Vec::<String>::new();
        let tag_json = get(Field::TagsJson);
        let tag_text = get(Field::Tags);
        if !tag_json.is_empty() || tag_text.trim_start().starts_with('[') {
            match serde_json::from_str::<Vec<String>>(if tag_json.is_empty() {
                tag_text
            } else {
                tag_json
            }) {
                Ok(v) => tags = v,
                Err(_) => item
                    .errors
                    .push("Метки: ожидается JSON-массив строк.".into()),
            }
        } else if !tag_text.is_empty() {
            tags = tag_text
                .split(';')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_owned)
                .collect();
        }
        if !tag_json.is_empty() && !tag_text.is_empty() {
            item.warnings
                .push("Сохранены метки из столбца JSON; обычный столбец меток пропущен.".into());
        }
        let mut custom_fields = Vec::<CustomField>::new();
        if !get(Field::CustomFields).is_empty() {
            match serde_json::from_str::<Vec<CustomField>>(get(Field::CustomFields)) {
                Ok(v) => custom_fields = v,
                Err(_) => item
                    .errors
                    .push("Доп. поля: ожидается JSON-массив объектов Name/Value.".into()),
            }
        }
        let (latitude, longitude) = coordinates(get(Field::Latitude), get(Field::Longitude))
            .unwrap_or_else(|e| {
                item.errors.push(e);
                (None, None)
            });
        let availability = availability(get(Field::Availability))
            .unwrap_or_else(|| {
                item.errors.push("Неизвестный статус доступности.".into());
                "unknown"
            })
            .to_owned();
        let checked_at = date_field(get(Field::CheckedAt), true).unwrap_or_else(|e| {
            item.errors.push(e);
            String::new()
        });
        let reminder_at = date_field(get(Field::ReminderAt), false).unwrap_or_else(|e| {
            item.errors.push(e);
            String::new()
        });
        let mut e = Entry {
            title: get(Field::Title).to_owned(),
            complex: get(Field::Complex).to_owned(),
            address: get(Field::Address).to_owned(),
            price,
            area,
            rooms: get(Field::Rooms).to_owned(),
            status: status.into(),
            link: get(Field::Link).to_owned(),
            notes: get(Field::Notes).to_owned(),
            description: get(Field::Description).to_owned(),
            tags,
            custom_fields,
            latitude,
            longitude,
            availability,
            checked_at,
            reminder_at,
            ..Entry::default()
        };
        if item.errors.is_empty() {
            if let Err(e) = validate(&mut e) {
                item.errors.push(e);
            }
        }
        if item.errors.is_empty() {
            let k = key(&e.link);
            if !k.is_empty() && !seen.insert(k) {
                item.warnings
                    .push("Ссылка уже встречается в файле; повтор может быть пропущен.".into());
            }
            item.entry = Some(e);
            total_valid += 1;
        }
        rows.push(item);
    }
    if rows.is_empty() {
        warnings.push("После заголовка нет данных.".into());
    }
    let total = rows.len();
    Ok(Preview {
        rows,
        total,
        valid: total_valid,
        invalid: total - total_valid,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_xlsxwriter::Workbook;
    use std::fs;

    #[test]
    fn csv_bom_semicolon_multiline_and_row_errors() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("bulk.csv");
        let text = "\u{feff}Объект;Цена;Площадь м²;Ссылка;Заметки;Статус\r\n\
        \"Квартира; двушка\";\"12,5 млн\";\"45,3\";https://example.invalid/flat;\"Он сказал \"\"да\"\"\nПроверить окна\";favorite\r\n\
        ;8000000;42;https://example.invalid/other;;new\r\n\
        Дом;9500000;55;file:///secret;;new\r\n";
        fs::write(&p, text).unwrap();
        let v = read(&p).unwrap();
        assert_eq!((v.total, v.valid, v.invalid), (3, 1, 2));
        let e = v.rows[0].entry.as_ref().unwrap();
        assert_eq!(e.title, "Квартира; двушка");
        assert_eq!(e.price, "12,5 млн");
        assert_eq!(e.area, "45,3");
        assert_eq!(e.notes, "Он сказал \"да\"\nПроверить окна");
        assert_eq!(e.status, "Избранное");
        assert_eq!(v.rows[0].row, 2);
        assert_eq!(v.rows[1].row, 4);
        assert_eq!(v.rows[2].row, 5);
        assert!(v.rows[1].entry.is_none());
        assert!(v.rows[2].entry.is_none());
        assert!(e.id.is_empty() && e.photos.is_empty());
    }

    #[test]
    fn csv_tab_comma_and_safety_limits() {
        let temp = tempfile::tempdir().unwrap();
        let tsv = temp.path().join("sample.tsv");
        fs::write(&tsv, b"Title\tPrice\nHome\t5000000\n").unwrap();
        assert_eq!(read(&tsv).unwrap().valid, 1);
        let (raw, w) = csv_rows(b"Title\tPriceNumeric\tArea\tLink\nHome\t12500000\t45.5\thttps://example.invalid/home\n").unwrap();
        let v = preview(raw, w).unwrap();
        assert_eq!(v.valid, 1);
        assert_eq!(v.rows[0].entry.as_ref().unwrap().area, "45.5");
        assert_eq!(v.rows[0].entry.as_ref().unwrap().price, "12500000");
        let (raw, w) = csv_rows(b"Title,Price,Notes\n\"Home, 2 rooms\",1000000,=1+2\n").unwrap();
        let v = preview(raw, w).unwrap();
        assert_eq!(v.rows[0].entry.as_ref().unwrap().title, "Home, 2 rooms");
        assert!(v.rows[0].entry.as_ref().unwrap().notes.is_empty());
        assert!(!v.rows[0].warnings.is_empty());
        let (raw, w) =
            csv_rows(b"sep=;\r\nTitle;Price\r\n\r\nHome;5000000\rAnother;6000000\r\n").unwrap();
        let v = preview(raw, w).unwrap();
        assert_eq!(v.rows[0].row, 4);
        assert_eq!(v.rows[1].row, 5);
        assert!(csv_rows(b"Title,Price\n\"unclosed,100\n").is_err());
        assert!(csv_rows(&[0xFF, 0xFE]).is_err());
        let excessive = format!("Title\n{}", "Home\n".repeat(MAX_ROWS + 1));
        assert!(csv_rows(excessive.as_bytes()).is_err());
        let repeated = b"Title,Name\nA,B\n";
        let (raw, w) = csv_rows(repeated).unwrap();
        assert!(preview(raw, w).is_err());
    }

    #[test]
    fn xlsx_export_headers_formulas_and_first_sheet() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("export.xlsx");
        let mut book = Workbook::new();
        let ws = book.add_worksheet();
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
            "Широта",
            "Долгота",
            "Доступность",
            "Дата проверки",
            "Напоминание",
        ];
        for (i, h) in headings.iter().enumerate() {
            ws.write_string(0, i as u16, *h).unwrap();
        }
        ws.write_string(1, 0, "Первый объект").unwrap();
        ws.write_string(1, 3, "10,5 млн").unwrap();
        ws.write_number(1, 4, 10_500_000).unwrap();
        ws.write_number(1, 6, 42.5).unwrap();
        ws.write_string(1, 9, "https://example.invalid/first")
            .unwrap();
        ws.write_string(1, 10, "=текст").unwrap();
        ws.write_string(1, 14, r#"["Срочно","Просмотр"]"#).unwrap();
        ws.write_string(1, 15, r#"[{"Name":"Этаж","Value":"5"}]"#)
            .unwrap();
        ws.write_number(1, 16, 55.7558).unwrap();
        ws.write_number(1, 17, 37.6173).unwrap();
        ws.write_string(1, 18, "available").unwrap();
        ws.write_string(1, 19, "2027-01-02T10:12:30+03:00").unwrap();
        let date = rust_xlsxwriter::ExcelDateTime::from_ymd(2027, 1, 6).unwrap();
        let format = rust_xlsxwriter::Format::new().set_num_format("yyyy-mm-dd");
        ws.write_datetime_with_format(1, 20, &date, &format)
            .unwrap();
        ws.write_string(2, 0, "Второй объект").unwrap();
        ws.write_formula(2, 4, "=1000000+1").unwrap();
        ws.write_string(2, 9, "not a URL").unwrap();
        ws.write_string(3, 0, "Третий объект").unwrap();
        ws.write_formula(3, 4, "=1000000+1").unwrap();
        ws.write_string(3, 9, "https://example.invalid/first")
            .unwrap();
        book.add_worksheet().write_string(0, 0, "Ignored").unwrap();
        book.save(&p).unwrap();
        let v = read(&p).unwrap();
        assert_eq!((v.total, v.valid, v.invalid), (3, 2, 1));
        let e = v.rows[0].entry.as_ref().unwrap();
        assert_eq!(e.price, "10,5 млн");
        assert_eq!(e.area, "42.5");
        assert_eq!(e.notes, "=текст");
        assert_eq!(e.tags.len(), 2);
        assert_eq!(e.custom_fields[0].name, "Этаж");
        assert_eq!(e.latitude, Some(55.7558));
        assert_eq!(e.longitude, Some(37.6173));
        assert_eq!(e.availability, "available");
        assert_eq!(e.checked_at, "2027-01-02T10:12:30+03:00");
        assert_eq!(e.reminder_at, "2027-01-06");
        assert!(e.photos.is_empty());
        let third = &v.rows[2];
        assert!(third.entry.as_ref().unwrap().price.is_empty());
        assert!(third.warnings.iter().any(|x| x.contains("формула")));
        assert!(third.warnings.iter().any(|x| x.contains("повтор")));
        assert!(v.warnings.iter().any(|x| x.contains("Остальные листы")));
    }

    #[test]
    fn v7_csv_coordinates_availability_and_dates() {
        let input = "Title;Latitude;Longitude;Availability;CheckedAt;ReminderAt\n\
            Good;55,7558;37,6173;Бронь;31.12.2026;2027-01-05\n\
            Missing;55;;available;;\n\
            Outside;91;37;available;;\n\
            BadStatus;55;37;maybe;;\n\
            BadDate;55;37;unknown;2027-02-29;\n\
            BadReminder;55;37;available;2027-01-02T10:12:30Z;2027-01-03T10:12:30Z\n\
            Old;;;;;\n";
        let (raw, warnings) = csv_rows(input.as_bytes()).unwrap();
        let p = preview(raw, warnings).unwrap();
        assert_eq!((p.total, p.valid, p.invalid), (7, 2, 5));
        let e = p.rows[0].entry.as_ref().unwrap();
        assert_eq!(e.latitude, Some(55.7558));
        assert_eq!(e.longitude, Some(37.6173));
        assert_eq!(e.availability, "reserved");
        assert_eq!(e.checked_at, "2026-12-31");
        assert_eq!(e.reminder_at, "2027-01-05");
        assert!(p.rows[1].errors[0].contains("координаты"));
        assert!(p.rows[2].errors[0].contains("координаты"));
        assert!(p.rows[3].errors[0].contains("доступности"));
        assert!(p.rows[4].errors[0].contains("Дата проверки"));
        assert!(p.rows[5].errors[0].contains("Напоминание"));
        assert!(p.rows[1..6].iter().all(|r| r.entry.is_none()));
        let old = p.rows[6].entry.as_ref().unwrap();
        assert_eq!((old.latitude, old.longitude), (None, None));
        assert_eq!(old.availability, "unknown");
        assert!(old.checked_at.is_empty() && old.reminder_at.is_empty());
    }

    #[test]
    fn rejects_too_wide_xlsx_and_file_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("wide.xlsx");
        let mut book = Workbook::new();
        let ws = book.add_worksheet();
        ws.write_string(0, 0, "Title").unwrap();
        ws.write_string(1, MAX_COLS as u16, "far").unwrap();
        book.save(&p).unwrap();
        assert!(read(&p).is_err());
        let p = dir.path().join("large.csv");
        File::create(&p).unwrap().set_len(MAX_FILE + 1).unwrap();
        assert!(read(&p).is_err());
    }
}
