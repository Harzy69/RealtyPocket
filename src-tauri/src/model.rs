use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::HashSet, fmt::Display};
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
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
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
