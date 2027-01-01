use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fmt::Display,
};
use url::Url;
pub type Rp<T> = Result<T, String>;
pub fn err(e: impl Display) -> String {
    e.to_string()
}
pub fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
fn nullable<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}
fn photos<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Photo>, D::Error> {
    Ok(Option::<Vec<Option<Photo>>>::deserialize(d)?
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect())
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Photo {
    #[serde(deserialize_with = "nullable")]
    pub kind: String,
    #[serde(deserialize_with = "nullable")]
    pub data: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct CustomField {
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    #[serde(deserialize_with = "nullable")]
    pub value: String,
}
fn nullable_vec<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Entry {
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    #[serde(deserialize_with = "nullable")]
    pub title: String,
    #[serde(deserialize_with = "nullable")]
    pub link: String,
    #[serde(deserialize_with = "nullable")]
    pub complex: String,
    #[serde(deserialize_with = "nullable")]
    pub address: String,
    #[serde(deserialize_with = "nullable")]
    pub price: String,
    #[serde(deserialize_with = "nullable")]
    pub area: String,
    #[serde(deserialize_with = "nullable")]
    pub rooms: String,
    #[serde(deserialize_with = "nullable")]
    pub status: String,
    #[serde(deserialize_with = "nullable")]
    pub notes: String,
    #[serde(deserialize_with = "nullable")]
    pub description: String,
    #[serde(deserialize_with = "nullable")]
    pub photo: String,
    #[serde(deserialize_with = "nullable")]
    pub updated: String,
    #[serde(deserialize_with = "photos")]
    pub photos: Vec<Photo>,
    #[serde(deserialize_with = "nullable_vec")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "nullable_vec")]
    pub custom_fields: Vec<CustomField>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    #[serde(deserialize_with = "nullable")]
    pub availability: String,
    #[serde(deserialize_with = "nullable")]
    pub checked_at: String,
    #[serde(deserialize_with = "nullable")]
    pub reminder_at: String,
}
impl Entry {
    pub fn normalize_gallery(&mut self) {
        self.photos.retain(|p| !p.data.is_empty());
        if self.photos.is_empty() && !self.photo.is_empty() {
            self.photos.push(Photo {
                kind: "Фото".into(),
                data: self.photo.clone(),
            })
        }
        for p in &mut self.photos {
            if p.kind.is_empty() {
                p.kind = "Фото".into()
            }
        }
        self.photo.clear();
    }
    pub fn normalize_extras(&mut self) -> Rp<()> {
        if self.tags.len() > 50 || self.custom_fields.len() > 30 {
            return Err("Не более 50 меток и 30 дополнительных полей.".into());
        }
        let mut tags = HashSet::new();
        let mut normalized = Vec::new();
        for tag in &self.tags {
            let tag = tag.trim();
            if tag.is_empty() {
                continue;
            }
            if tag.chars().count() > 80 || tag.chars().any(char::is_control) {
                return Err("Метка должна содержать не более 80 символов.".into());
            }
            if tags.insert(tag.to_lowercase()) {
                normalized.push(tag.to_owned());
            }
        }
        self.tags = normalized;
        let mut names = HashSet::new();
        for field in &mut self.custom_fields {
            field.name = field.name.trim().to_owned();
            if field.name.is_empty()
                || field.name.chars().count() > 100
                || field.name.chars().any(char::is_control)
                || !names.insert(field.name.to_lowercase())
            {
                return Err("У дополнительных полей должны быть разные непустые названия (до 100 символов).".into());
            }
            if field.value.chars().count() > 2000
                || field
                    .value
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            {
                return Err("Значение дополнительного поля — не более 2000 символов.".into());
            }
        }
        // Keep serialized values small enough for a lossless XLSX cell.
        if serde_json::to_string(&self.tags)
            .map_err(err)?
            .encode_utf16()
            .count()
            > 30_000
            || serde_json::to_string(&self.custom_fields)
                .map_err(err)?
                .encode_utf16()
                .count()
                > 30_000
        {
            return Err("Слишком много данных в метках или дополнительных полях.".into());
        }
        Ok(())
    }
    pub fn search_key(&self) -> String {
        [
            &self.title,
            &self.complex,
            &self.address,
            &self.price,
            &self.area,
            &self.rooms,
            &self.link,
            &self.notes,
            &self.description,
        ]
        .into_iter()
        .chain(self.tags.iter())
        .chain(self.custom_fields.iter().flat_map(|f| [&f.name, &f.value]))
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
    }
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Filters {
    pub query: String,
    pub status: String,
    pub min_price: String,
    pub max_price: String,
    pub min_area: String,
    pub max_area: String,
    pub rooms: String,
    pub complex: String,
    pub address: String,
    pub collection_id: String,
    pub tag: String,
    pub custom_name: String,
    pub custom_value: String,
    pub radius_lat: Option<f64>,
    pub radius_lon: Option<f64>,
    pub radius_km: Option<f64>,
    pub availability: String,
    pub due_only: bool,
    pub today: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub complex: String,
    pub address: String,
    pub price: String,
    pub area: String,
    pub rooms: String,
    pub status: String,
    pub updated: String,
    pub link: String,
    pub photo_count: u32,
    pub price_num: Option<f64>,
    pub area_num: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_fields: Vec<CustomField>,
    #[serde(default)]
    pub latitude: Option<f64>,
    #[serde(default)]
    pub longitude: Option<f64>,
    #[serde(default = "default_availability")]
    pub availability: String,
    #[serde(default)]
    pub checked_at: String,
    #[serde(default)]
    pub reminder_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<f64>,
}
#[derive(Debug, Serialize)]
pub struct Catalog {
    pub rows: Vec<Summary>,
    pub total: usize,
    pub favorite: usize,
    pub review: usize,
    pub status_counts: std::collections::BTreeMap<String, usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub count: usize,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CollectionProfile {
    #[serde(deserialize_with = "nullable")]
    pub budget_min: String,
    #[serde(deserialize_with = "nullable")]
    pub budget_max: String,
    #[serde(deserialize_with = "nullable")]
    pub area_min: String,
    #[serde(deserialize_with = "nullable")]
    pub area_max: String,
    #[serde(deserialize_with = "nullable")]
    pub rooms: String,
    #[serde(deserialize_with = "nullable")]
    pub requirements: String,
    #[serde(deserialize_with = "nullable")]
    pub client_label: String,
    #[serde(deserialize_with = "nullable")]
    pub note: String,
}
impl CollectionProfile {
    pub fn normalize(&mut self) -> Rp<()> {
        for (text, max, multiline) in [
            (&mut self.budget_min, 80, false),
            (&mut self.budget_max, 80, false),
            (&mut self.area_min, 80, false),
            (&mut self.area_max, 80, false),
            (&mut self.rooms, 16, false),
            (&mut self.requirements, 1000, true),
            (&mut self.client_label, 120, false),
            (&mut self.note, 4000, true),
        ] {
            *text = text.trim().to_owned();
            if text.chars().count() > max
                || text
                    .chars()
                    .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')))
            {
                return Err(
                    "Одно из полей профиля слишком длинное или содержит недопустимые символы."
                        .into(),
                );
            }
        }
        let bound = |s: &str, price: bool| -> Rp<Option<f64>> {
            if s.is_empty() {
                return Ok(None);
            }
            let value = if s == "0" {
                Some(0.0)
            } else if price {
                number(s, true)
            } else {
                area_number(s)
            };
            value.map(Some).ok_or(
                if price {
                    "Укажите корректные границы бюджета в рублях."
                } else {
                    "Укажите корректные границы площади в м²."
                }
                .into(),
            )
        };
        for (min, max, price) in [
            (&self.budget_min, &self.budget_max, true),
            (&self.area_min, &self.area_max, false),
        ] {
            if let (Some(a), Some(b)) = (bound(min, price)?, bound(max, price)?) {
                if a > b {
                    return Err(if price {
                        "Минимальный бюджет больше максимального."
                    } else {
                        "Минимальная площадь больше максимальной."
                    }
                    .into());
                }
            }
        }
        if !matches!(self.rooms.as_str(), "" | "Все" | "Студия" | "5+")
            && !self
                .rooms
                .parse::<u8>()
                .is_ok_and(|v| (1..=20).contains(&v))
        {
            return Err("Выберите корректное количество комнат.".into());
        }
        if self.rooms == "Все" {
            self.rooms.clear();
        } else if let Ok(rooms) = self.rooms.parse::<u8>() {
            self.rooms = rooms.to_string();
        }
        if self.requirements.split_whitespace().count() > 80 {
            return Err("Не более 80 ключевых слов для подбора.".into());
        }
        Ok(())
    }
    pub fn filters(&self) -> Filters {
        Filters {
            query: self.requirements.clone(),
            min_price: self.budget_min.clone(),
            max_price: self.budget_max.clone(),
            min_area: self.area_min.clone(),
            max_area: self.area_max.clone(),
            rooms: self.rooms.clone(),
            ..Filters::default()
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SavedSearch {
    pub id: String,
    pub name: String,
    pub filters: Filters,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PriceChange {
    pub changed_at: String,
    pub old_price: Option<f64>,
    pub new_price: f64,
    pub old_price_text: Option<String>,
    pub new_price_text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckEvent {
    pub checked_at: String,
    pub availability: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Reminder {
    pub entry_id: String,
    pub title: String,
    pub reminder_at: String,
    pub availability: String,
    pub checked_at: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct DashboardRecent {
    pub id: String,
    pub title: String,
    pub status: String,
    pub availability: String,
    pub updated: String,
    pub created_at: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct DashboardStats {
    pub total: usize,
    pub status_counts: BTreeMap<String, usize>,
    pub availability_counts: BTreeMap<String, usize>,
    pub photo_count: usize,
    pub with_photos: usize,
    pub price_known: usize,
    pub area_known: usize,
    pub price_m2_known: usize,
    pub median_price: Option<f64>,
    pub median_price_m2: Option<f64>,
    pub median_area: Option<f64>,
    pub due_reminders: usize,
    pub recent_updated: Vec<DashboardRecent>,
    pub recent_added: Vec<DashboardRecent>,
    pub created_known: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UiPreferences {
    pub columns: Vec<String>,
    pub sort: String,
    pub direction: String,
    pub cards: bool,
}
impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            columns: ["title", "price", "area", "rooms", "status"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            sort: "updated".into(),
            direction: "desc".into(),
            cards: false,
        }
    }
}
const UI_COLUMNS: &[&str] = &[
    "title",
    "price",
    "area",
    "rooms",
    "status",
    "availability",
    "tags",
    "updated",
    "checked_at",
    "reminder_at",
    "address",
    "complex",
    "price_m2",
];
impl UiPreferences {
    pub fn normalize(&mut self) -> Rp<()> {
        if self.columns.len() > UI_COLUMNS.len() || !self.columns.iter().any(|c| c == "title") {
            return Err("В настройках таблицы должна быть колонка «Объект».".into());
        }
        let mut seen = HashSet::new();
        if self
            .columns
            .iter()
            .any(|c| !UI_COLUMNS.contains(&c.as_str()) || !seen.insert(c.clone()))
        {
            return Err("Неизвестная или повторяющаяся колонка таблицы.".into());
        }
        if !UI_COLUMNS.contains(&self.sort.as_str()) {
            return Err("Неизвестный параметр сортировки.".into());
        }
        if !matches!(self.direction.as_str(), "asc" | "desc") {
            return Err("Неверное направление сортировки.".into());
        }
        self.columns.retain(|c| c != "title");
        self.columns.insert(0, "title".into());
        Ok(())
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BatchPatch {
    pub status: Option<String>,
    pub add_tags: Vec<String>,
    pub remove_tags: Vec<String>,
    pub reminder_at: Option<String>,
    pub expected_updated: Option<BTreeMap<String, String>>,
}
impl BatchPatch {
    pub fn normalize(&mut self) -> Rp<()> {
        if self.status.as_ref().is_some_and(|s| {
            !matches!(s.as_str(), "Новый" | "Рассматриваю" | "Избранное" | "Архив")
        }) {
            return Err("Выберите допустимый статус объекта.".into());
        }
        for tags in [&mut self.add_tags, &mut self.remove_tags] {
            let mut e = Entry {
                tags: std::mem::take(tags),
                ..Entry::default()
            };
            e.normalize_extras()?;
            *tags = e.tags;
        }
        let added: HashSet<_> = self.add_tags.iter().map(|t| t.to_lowercase()).collect();
        if self
            .remove_tags
            .iter()
            .any(|t| added.contains(&t.to_lowercase()))
        {
            return Err("Нельзя одновременно добавлять и удалять одну и ту же метку.".into());
        }
        if let Some(date) = &mut self.reminder_at {
            *date = date.trim().to_owned();
            if !date.is_empty() && !valid_date(date) {
                return Err("Укажите дату напоминания в формате ГГГГ-ММ-ДД.".into());
            }
        }
        if self.status.is_none()
            && self.add_tags.is_empty()
            && self.remove_tags.is_empty()
            && self.reminder_at.is_none()
        {
            return Err("Выберите хотя бы одно изменение.".into());
        }
        if let Some(expected) = &self.expected_updated {
            if expected.len() > 500 || expected.values().any(|v| v.len() > 100) {
                return Err("Некорректная предварительная проверка выбранных объектов.".into());
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct BatchResult {
    pub selected: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub expected_updated: BTreeMap<String, String>,
}
pub fn default_availability() -> String {
    "unknown".into()
}
pub fn valid_availability(value: &str) -> bool {
    matches!(value, "unknown" | "available" | "unavailable" | "reserved")
}
pub fn valid_coords(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
}
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = s[0..4].parse::<i32>() else {
        return false;
    };
    let Ok(month) = s[5..7].parse::<u8>() else {
        return false;
    };
    let Ok(day) = s[8..10].parse::<u8>() else {
        return false;
    };
    let Ok(month) = time::Month::try_from(month) else {
        return false;
    };
    year >= 1 && time::Date::from_calendar_date(year, month, day).is_ok()
}
pub fn valid_checked_at(s: &str) -> bool {
    if valid_date(s) {
        return true;
    }
    let Some((date, clock)) = s.split_once('T') else {
        return false;
    };
    if !valid_date(date) || !clock.is_ascii() {
        return false;
    }
    let (main, tz_ok) = if let Some(main) = clock.strip_suffix('Z') {
        (main, true)
    } else if let Some((i, _)) = clock.char_indices().find(|(_, c)| matches!(c, '+' | '-')) {
        let (main, zone) = clock.split_at(i);
        let z = zone.as_bytes();
        let valid = z.len() == 6
            && z[3] == b':'
            && z[1..3].iter().chain(z[4..6].iter()).all(u8::is_ascii_digit)
            && zone[1..3].parse::<u8>().is_ok_and(|v| v <= 23)
            && zone[4..6].parse::<u8>().is_ok_and(|v| v <= 59);
        (main, valid)
    } else {
        ("", false)
    };
    if !tz_ok {
        return false;
    }
    let (clock, fraction_ok) = if let Some((clock, fraction)) = main.split_once('.') {
        (
            clock,
            !fraction.is_empty()
                && fraction.len() <= 9
                && fraction.bytes().all(|b| b.is_ascii_digit()),
        )
    } else {
        (main, true)
    };
    let b = clock.as_bytes();
    fraction_ok
        && b.len() == 8
        && b[2] == b':'
        && b[5] == b':'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 2 || i == 5 || c.is_ascii_digit())
        && clock[0..2].parse::<u8>().is_ok_and(|v| v <= 23)
        && clock[3..5].parse::<u8>().is_ok_and(|v| v <= 59)
        && clock[6..8].parse::<u8>().is_ok_and(|v| v <= 59)
}
pub fn today_utc() -> String {
    let n = now();
    n.get(..10).unwrap_or_default().into()
}
/// Great-circle distance in kilometers, without a network or a map provider.
pub fn haversine_km(lat: f64, lon: f64, other_lat: f64, other_lon: f64) -> f64 {
    let (lat, other_lat) = (lat.to_radians(), other_lat.to_radians());
    let a = ((other_lat - lat) / 2.0).sin().powi(2)
        + lat.cos() * other_lat.cos() * ((other_lon - lon).to_radians() / 2.0).sin().powi(2);
    6371.0088 * 2.0 * a.clamp(0.0, 1.0).sqrt().asin()
}
impl Entry {
    pub fn normalize_location(&mut self) -> Rp<()> {
        match (self.latitude, self.longitude) {
            (None, None) => {}
            (Some(lat), Some(lon)) if valid_coords(lat, lon) => {}
            _ => {
                return Err(
                    "Укажите обе координаты: широта от -90 до 90, долгота от -180 до 180.".into(),
                );
            }
        }
        self.availability = self.availability.trim().to_ascii_lowercase();
        if self.availability.is_empty() {
            self.availability = default_availability()
        }
        if !valid_availability(&self.availability) {
            return Err("Неизвестный статус доступности.".into());
        }
        self.checked_at = self.checked_at.trim().to_owned();
        self.reminder_at = self.reminder_at.trim().to_owned();
        if !self.checked_at.is_empty() && !valid_checked_at(&self.checked_at) {
            return Err("Некорректная дата проверки.".into());
        }
        if !self.reminder_at.is_empty() && !valid_date(&self.reminder_at) {
            return Err("Укажите дату напоминания в формате ГГГГ-ММ-ДД.".into());
        }
        Ok(())
    }
}
pub fn checked_url(s: &str) -> Rp<Url> {
    let u =
        Url::parse(s.trim()).map_err(|_| "Нужна корректная ссылка HTTP или HTTPS.".to_string())?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("Нужна ссылка HTTP/HTTPS без логина и пароля.".into());
    }
    Ok(u)
}
pub fn key(s: &str) -> String {
    crate::duplicate::canonical_link(s)
}
/// Parse a single known RUB amount; ranges, foreign currencies, unknown and
/// estimated values cannot be treated as an exact price.
fn rub_amount(raw: &str) -> Option<f64> {
    let raw = raw.trim().to_lowercase();
    let mut s = raw.as_str();
    for suffix in ["рублей", "рубля", "руб.", "руб", "₽", "rub"] {
        if let Some(n) = s.strip_suffix(suffix) {
            s = n.trim_end();
            break;
        }
    }
    let mut multiplier = 1.0;
    for (suffix, scale) in [
        ("миллионов", 1_000_000.0),
        ("миллиона", 1_000_000.0),
        ("миллион", 1_000_000.0),
        ("млн.", 1_000_000.0),
        ("млн", 1_000_000.0),
        ("тысяч", 1000.0),
        ("тысячи", 1000.0),
        ("тысяча", 1000.0),
        ("тыс.", 1000.0),
        ("тыс", 1000.0),
    ] {
        if let Some(n) = s.strip_suffix(suffix) {
            s = n.trim_end();
            multiplier = scale;
            break;
        }
    }
    let parsed = exact_decimal(s)?;
    let value = (parsed * multiplier * 100.0).round() / 100.0;
    if value.is_finite() && value > 0.0 && value <= 1e15 {
        Some(value)
    } else {
        None
    }
}
fn exact_decimal(s: &str) -> Option<f64> {
    let parts: Vec<_> = s.split_whitespace().collect();
    if parts.len() > 1 {
        if parts[0].len() > 3 || !parts[0].chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        for (i, part) in parts.iter().enumerate().skip(1) {
            let digits = part.split([',', '.']).next()?;
            if digits.len() != 3
                || !digits.chars().all(|c| c.is_ascii_digit())
                || (i != parts.len() - 1 && part.len() != 3)
            {
                return None;
            }
        }
    }
    let compact = parts.concat().replace(',', ".");
    if !compact.chars().all(|c| c.is_ascii_digit() || c == '.')
        || compact.starts_with('.')
        || compact.ends_with('.')
    {
        return None;
    }
    compact.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Accept a single positive area in square metres, not ranges or dimensions.
pub fn area_number(raw: &str) -> Option<f64> {
    let raw = raw.trim().to_lowercase();
    let mut s = raw.as_str();
    for suffix in [
        "кв. м.",
        "кв. м",
        "кв.м.",
        "кв.м",
        "кв м",
        "м^2",
        "м²",
        "м2",
        "m²",
        "m2",
        "sq m",
        "sqm",
    ] {
        if let Some(value) = s.strip_suffix(suffix) {
            s = value.trim_end();
            break;
        }
    }
    exact_decimal(s).filter(|v| *v > 0.0)
}

pub fn number(raw: &str, price: bool) -> Option<f64> {
    if price {
        return rub_amount(raw);
    }
    let raw = raw.trim().to_lowercase();
    if raw.is_empty() {
        return None;
    }
    let mut buf = String::new();
    let mut started = false;
    let mut decimal = false;
    for c in raw.chars() {
        if c.is_ascii_digit() {
            buf.push(c);
            started = true
        } else if started && c.is_whitespace() {
            continue;
        } else if started && (c == '.' || c == ',') && !decimal {
            buf.push('.');
            decimal = true
        } else if started {
            break;
        }
    }
    let v = buf.trim_end_matches('.').parse::<f64>().ok()?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    Some(v)
}
pub fn validate(e: &mut Entry) -> Rp<()> {
    e.title = e.title.trim().to_owned();
    e.link = e.link.trim().to_owned();
    if e.title.is_empty() {
        return Err("Укажите название объекта.".into());
    }
    if !e.link.is_empty() {
        checked_url(&e.link)?;
    }
    for value in [
        &e.title,
        &e.link,
        &e.complex,
        &e.address,
        &e.price,
        &e.area,
        &e.rooms,
        &e.status,
        &e.notes,
        &e.description,
    ] {
        if value.len() > 200_000 {
            return Err("Слишком длинное поле.".into());
        }
    }
    if !["Новый", "Рассматриваю", "Избранное", "Архив"].contains(&e.status.as_str())
    {
        return Err("Выберите статус объекта.".into());
    }
    e.normalize_gallery();
    e.normalize_extras()?;
    e.normalize_location()?;
    if e.photos.len() > 12 {
        return Err("Не более 12 фотографий и планировок.".into());
    }
    for p in &e.photos {
        if p.data.len() > 17_000_000 {
            return Err("Слишком большое изображение.".into());
        }
        if !["Фото", "Планировка"].contains(&p.kind.as_str()) {
            return Err("Неверный тип изображения.".into());
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extra_models_default_and_validate() {
        let mut old: Entry =
            serde_json::from_str(r#"{"Title":"Старая карточка","Tags":null,"CustomFields":null}"#)
                .unwrap();
        assert!(old.tags.is_empty());
        assert!(old.custom_fields.is_empty());
        old.tags = vec!["  Центр ".into(), "центр".into(), "Тихо".into(), " ".into()];
        old.custom_fields = vec![CustomField {
            name: " Этаж ".into(),
            value: "Десятый".into(),
        }];
        old.normalize_extras().unwrap();
        assert_eq!(old.tags, vec!["Центр", "Тихо"]);
        assert_eq!(old.custom_fields[0].name, "Этаж");
        assert!(old.search_key().contains("центр"));
        assert!(old.search_key().contains("этаж"));
        assert!(old.search_key().contains("десятый"));
        old.custom_fields.push(CustomField {
            name: "ЭТАЖ".into(),
            value: "Другой".into(),
        });
        assert!(old.normalize_extras().is_err());
    }
    #[test]
    fn coordinates_calendar_and_distance() {
        assert!(valid_coords(0.0, 0.0));
        assert!(valid_coords(-90.0, 180.0));
        assert!(!valid_coords(91.0, 0.0));
        assert!(!valid_coords(0.0, 181.0));
        assert!(!valid_coords(f64::NAN, 0.0));
        assert!(valid_date("2028-02-29"));
        assert!(!valid_date("2027-02-29"));
        assert!(!valid_date("2027-2-01"));
        assert!(!valid_date("0000-01-01"));
        assert!(!valid_date("2027-04-31"));
        assert!(valid_checked_at("2027-01-01T01:02:03.123456789Z"));
        assert!(valid_checked_at("2027-01-01T01:02:03+03:00"));
        assert!(valid_checked_at("2027-01-01"));
        assert!(!valid_checked_at("2027-01-01T25:02:03Z"));
        assert!(!valid_checked_at("2027-01-01T01:02:03+03:75"));
        assert!(valid_checked_at(&now()));
        assert!(haversine_km(0., 0., 0., 0.).abs() < 1e-10);
        assert!((haversine_km(0., 0., 0., 1.) - 111.195).abs() < 0.01);
        assert!((haversine_km(0., 179.9, 0., -179.9) - 22.239).abs() < 0.01);
        assert!((haversine_km(0., 0., 0., 180.) - 20015.114).abs() < 0.1);
        let mut e = Entry::default();
        e.latitude = Some(0.0);
        assert!(e.normalize_location().is_err());
        e.longitude = Some(0.0);
        e.reminder_at = "2027-02-29".into();
        assert!(e.normalize_location().is_err());
        e.reminder_at = "2028-02-29".into();
        e.normalize_location().unwrap();
        assert_eq!(e.availability, "unknown");
    }
    #[test]
    fn client_profile_validates_ranges_without_treating_notes_as_search() {
        let mut p = CollectionProfile {
            budget_min: " 8 млн ".into(),
            budget_max: "10 000 000 ₽".into(),
            area_min: "35".into(),
            area_max: "50 м²".into(),
            rooms: "1".into(),
            requirements: " парк  метро ".into(),
            client_label: " Клиент A ".into(),
            note: "Свободный текст".into(),
        };
        p.normalize().unwrap();
        assert_eq!(p.client_label, "Клиент A");
        let f = p.filters();
        assert_eq!(f.query, "парк  метро");
        assert_eq!(f.min_price, "8 млн");
        assert_eq!(f.max_area, "50 м²");
        assert_eq!(f.rooms, "1");
        let mut canonical = p.clone();
        canonical.rooms = "+05".into();
        canonical.normalize().unwrap();
        assert_eq!(canonical.rooms, "5");
        assert!(f.collection_id.is_empty());
        assert!(!f.query.contains("Свободный"));
        let mut invalid = p.clone();
        invalid.budget_max = "7 млн".into();
        assert!(invalid.normalize().is_err());
        invalid = p.clone();
        invalid.area_max = "34".into();
        assert!(invalid.normalize().is_err());
        invalid = p.clone();
        invalid.budget_min = "10 USD".into();
        assert!(invalid.normalize().is_err());
        invalid = p.clone();
        invalid.rooms = "1,5".into();
        assert!(invalid.normalize().is_err());
        invalid = p.clone();
        invalid.requirements = (0..81).map(|_| "слово").collect::<Vec<_>>().join(" ");
        assert!(invalid.normalize().is_err());
        let mut default: CollectionProfile = serde_json::from_str("{}").unwrap();
        default.normalize().unwrap();
        assert_eq!(default, CollectionProfile::default());
    }
    #[test]
    fn preferences_allowlist_and_batch_patch_validation() {
        let mut good = UiPreferences {
            columns: vec!["price".into(), "title".into(), "availability".into()],
            sort: "price_m2".into(),
            direction: "asc".into(),
            cards: true,
        };
        good.normalize().unwrap();
        assert_eq!(good.columns, vec!["title", "price", "availability"]);
        for mut bad in [
            UiPreferences {
                columns: vec!["title".into(), "private".into()],
                ..UiPreferences::default()
            },
            UiPreferences {
                columns: vec!["price".into()],
                ..UiPreferences::default()
            },
            UiPreferences {
                columns: vec!["title".into(), "title".into()],
                ..UiPreferences::default()
            },
            UiPreferences {
                sort: "DROP".into(),
                ..UiPreferences::default()
            },
            UiPreferences {
                direction: "descending".into(),
                ..UiPreferences::default()
            },
        ] {
            assert!(bad.normalize().is_err());
        }
        let mut patch = BatchPatch {
            status: Some("Избранное".into()),
            add_tags: vec![" Метка ".into(), "МЕТКА".into()],
            remove_tags: vec!["Старая".into()],
            reminder_at: Some("2028-02-29".into()),
            ..BatchPatch::default()
        };
        patch.normalize().unwrap();
        assert_eq!(patch.add_tags, vec!["Метка"]);
        patch.remove_tags.push("метка".into());
        assert!(patch.normalize().is_err());
        assert!(
            BatchPatch {
                status: Some("available".into()),
                ..BatchPatch::default()
            }
            .normalize()
            .is_err()
        );
        assert!(
            BatchPatch {
                reminder_at: Some("2027-02-29".into()),
                ..BatchPatch::default()
            }
            .normalize()
            .is_err()
        );
        assert!(BatchPatch::default().normalize().is_err());
    }
    #[test]
    fn numbers_urls() {
        assert_eq!(number("9 800 000 ₽", true), Some(9_800_000.0));
        assert_eq!(number("12,5 млн", true), Some(12_500_000.0));
        assert_eq!(number("37,8 м²", false), Some(37.8));
        assert_eq!(area_number("37,8 м²"), Some(37.8));
        assert_eq!(area_number("37,125 кв. м"), Some(37.125));
        assert_eq!(area_number("30–40 м²"), None);
        assert_eq!(area_number("0"), None);
        assert_eq!(number("100 USD", true), None);
        assert_eq!(number("1,001 млн ₽", true), Some(1_001_000.0));
        assert_eq!(number("1 001 000 руб.", true), Some(1_001_000.0));
        assert_eq!(number("950 тыс. руб", true), Some(950_000.0));
        for raw in [
            "по запросу",
            "0",
            "от 10 млн",
            "10–12 млн",
            "120 000 тенге",
            "1 000 €/мес",
            "25 000 ₽/мес",
            "-10 млн",
            "1 23",
            "100 USD",
            "100 CHF",
        ] {
            assert_eq!(number(raw, true), None, "{raw}");
        }
        assert_eq!(key("https://example.com/a/#x"), "https://example.com/a/#x");
        assert!(key("file:///C:/test").is_empty())
    }
}
