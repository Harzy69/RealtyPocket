//! Conservative duplicate suggestions. Only a canonical URL is exact; matching
//! apartment characteristics are a warning for the user, never a merge.
use crate::model::{Entry, Summary, area_number, checked_url};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

const MAX_MATCHES: usize = 12;

/// Remove only well-known analytics parameters. Leave unknown parameter names,
/// repeated values, ordering, and fragments intact: these can identify a listing.
pub fn canonical_link(raw: &str) -> String {
    let Ok(mut url) = checked_url(raw) else {
        return String::new();
    };
    if let Some(query) = url.query() {
        let retained: Vec<&str> = query.split('&').filter(|part| !tracking(part)).collect();
        if retained.len() != query.split('&').count() {
            let new_query = retained.join("&");
            url.set_query(if new_query.is_empty() {
                None
            } else {
                Some(new_query.as_str())
            });
        }
    }
    if url.query() == Some("") {
        url.set_query(None);
    }
    if url.fragment() == Some("") {
        url.set_fragment(None);
    }
    let canonical = url.to_string();
    if url.query().is_none() && url.fragment().is_none() {
        // Keep the existing app's non-query trailing-slash normalization.
        canonical.trim_end_matches('/').to_owned()
    } else {
        canonical
    }
}

fn tracking(part: &str) -> bool {
    let name = part.split_once('=').map_or(part, |(key, _)| key);
    let Some((decoded, _)) = url::form_urlencoded::parse(name.as_bytes()).next() else {
        return false;
    };
    matches!(
        decoded.to_ascii_lowercase().as_str(),
        "utm_source"
            | "utm_medium"
            | "utm_campaign"
            | "utm_id"
            | "utm_term"
            | "utm_content"
            | "utm_source_platform"
            | "utm_creative_format"
            | "utm_marketing_tactic"
            | "gclid"
            | "dclid"
            | "gbraid"
            | "wbraid"
            | "fbclid"
            | "yclid"
            | "ymclid"
            | "msclkid"
    )
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct DuplicateMatch {
    pub id: String,
    pub title: String,
    pub reason: String,
    pub exact: bool,
}

fn normalize(raw: &str) -> String {
    if raw.len() > 8192 {
        // Oversized descriptions are not apartment identifiers.
        return String::new();
    }
    let mut result = String::new();
    let mut space = false;
    for ch in raw.chars().flat_map(char::to_lowercase) {
        let ch = if ch == 'ё' { 'е' } else { ch };
        if ch.is_alphanumeric() {
            if space && !result.is_empty() {
                result.push(' ');
            }
            result.push(ch);
            space = false;
        } else {
            space = true;
        }
    }
    result
}

fn room_count(raw: &str) -> Option<u8> {
    let n = normalize(raw);
    if matches!(n.as_str(), "студия" | "студ" | "studio" | "квартира студия")
    {
        return Some(0);
    }
    if let Ok(value) = n.parse::<u8>() {
        return (1..=15).contains(&value).then_some(value);
    }
    let (number, suffix) = n.split_once(' ')?;
    let value = number.parse::<u8>().ok()?;
    if !(1..=15).contains(&value) {
        return None;
    }
    if matches!(
        suffix,
        "к" | "ком"
            | "комн"
            | "комната"
            | "комнаты"
            | "комнат"
            | "комнатная"
            | "комнатная квартира"
            | "комнатные"
            | "комнатный"
            | "room"
            | "rooms"
    ) {
        Some(value)
    } else {
        None
    }
}

fn address_key(raw: &str) -> String {
    let n = normalize(raw);
    // A city or street without a house number is too broad.
    let tokens: Vec<&str> = n.split_whitespace().collect();
    if tokens.len() >= 2
        && n.chars().any(|c| c.is_ascii_digit())
        && tokens.iter().any(|t| t.chars().any(char::is_alphabetic))
    {
        n
    } else {
        String::new()
    }
}

fn distinctive(word: &str) -> bool {
    if word.chars().filter(|c| c.is_alphabetic()).count() < 3 {
        return false;
    }
    if [
        "квартир",
        "комнат",
        "апартамент",
        "студи",
        "этаж",
        "новостро",
        "однокомнат",
        "двухкомнат",
        "трехкомнат",
        "четырехкомнат",
        "пятикомнат",
        "прода",
        "однуш",
        "двуш",
        "треш",
        "четыреш",
        "ремонт",
        "светл",
        "простор",
        "уют",
        "красив",
        "выгод",
        "сроч",
        "хорош",
        "отлич",
        "вид",
        "готов",
        "новом",
        "доме",
    ]
    .iter()
    .any(|prefix| word.starts_with(prefix))
    {
        return false;
    }
    !matches!(
        word,
        "комн"
            | "жилой"
            | "жилое"
            | "комплекс"
            | "недвижимость"
            | "объект"
            | "дом"
            | "евро"
            | "площадь"
            | "метры"
            | "город"
            | "область"
            | "район"
            | "москва"
            | "санкт"
            | "петербург"
            | "спб"
            | "новосибирск"
            | "квартира"
            | "sale"
            | "flat"
            | "apartment"
            | "room"
            | "rooms"
            | "studio"
            | "неизвестно"
            | "указано"
    )
}

fn complex_key(raw: &str) -> String {
    let n = normalize(raw);
    let n = n
        .strip_prefix("жилой комплекс ")
        .or_else(|| n.strip_prefix("жк "))
        .unwrap_or(&n);
    if n.split_whitespace().any(distinctive) {
        n.to_owned()
    } else {
        String::new()
    }
}

fn title_key(raw: &str) -> String {
    let n = normalize(raw);
    let distinctive_words = n.split_whitespace().filter(|s| distinctive(s)).count();
    let project_marker =
        n.split_whitespace().any(|word| word == "жк") || n.contains("жилой комплекс");
    // Generic headlines ("2-комнатная квартира") are never identifiers.
    // Accept a marked named project or at least two meaningful words.
    if distinctive_words >= 2 || (project_marker && distinctive_words >= 1) {
        n
    } else {
        String::new()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Address,
    Complex,
    Title,
}
const KINDS: [Kind; 3] = [Kind::Address, Kind::Complex, Kind::Title];
type GroupKey = (Kind, u8, u32, String);

struct Shape {
    address: String,
    address_hint: String,
    complex: String,
    title: String,
    rooms: u8,
    area: f64,
}

impl Shape {
    fn new(address: &str, complex: &str, title: &str, rooms: &str, area: &str) -> Option<Self> {
        let rooms = room_count(rooms)?;
        let area = area_number(area)?;
        // Exclude absurd/malformed values, and keep integer bucket arithmetic safe.
        if area > 100_000_000.0 {
            return None;
        }
        let shape = Self {
            address: address_key(address),
            address_hint: normalize(address),
            complex: complex_key(complex),
            title: title_key(title),
            rooms,
            area,
        };
        KINDS
            .iter()
            .any(|&kind| !shape.place(kind).is_empty())
            .then_some(shape)
    }

    fn place(&self, kind: Kind) -> &str {
        match kind {
            Kind::Address => &self.address,
            Kind::Complex => &self.complex,
            Kind::Title => &self.title,
        }
    }

    fn bucket(&self) -> u32 {
        self.area.floor() as u32
    }

    fn key(&self, kind: Kind, bucket: u32) -> GroupKey {
        (kind, self.rooms, bucket, self.place(kind).to_owned())
    }

    fn near(&self, other: &Self, kind: Kind) -> bool {
        if self.rooms != other.rooms {
            return false;
        }
        // A shared complex or title cannot overcome explicitly different houses.
        if kind != Kind::Address && !self.address_hint.is_empty() && !other.address_hint.is_empty()
        {
            if !self.address.is_empty() && !other.address.is_empty() {
                if self.address != other.address {
                    return false;
                }
            } else {
                // Incomplete addresses still help rule out different named
                // locations. One may simply contain more address detail.
                let a = format!(" {} ", self.address_hint);
                let b = format!(" {} ", other.address_hint);
                if !a.contains(&b) && !b.contains(&a) {
                    return false;
                }
            }
        }
        if kind == Kind::Title
            && !self.complex.is_empty()
            && !other.complex.is_empty()
            && self.complex != other.complex
        {
            return false;
        }
        let tolerance = (self.area.min(other.area) * 0.01).clamp(0.5, 1.0);
        (self.area - other.area).abs() <= tolerance + 1e-8
    }

    fn reason(kind: Kind) -> &'static str {
        match kind {
            Kind::Address => "Совпадают адрес и комнатность, близкая площадь.",
            Kind::Complex => "Совпадают ЖК и комнатность, близкая площадь.",
            Kind::Title => "Совпадают название и комнатность, близкая площадь.",
        }
    }
}

struct Row<'a> {
    summary: &'a Summary,
    shape: Option<Shape>,
}

struct DuplicateIndex<'a> {
    rows: Vec<Row<'a>>,
    urls: HashMap<String, Vec<usize>>,
    groups: HashMap<GroupKey, Vec<usize>>,
}

impl<'a> DuplicateIndex<'a> {
    fn new(summaries: &'a [Summary]) -> Self {
        let mut index = Self {
            rows: Vec::with_capacity(summaries.len()),
            urls: HashMap::new(),
            groups: HashMap::new(),
        };
        for summary in summaries {
            let id = index.rows.len();
            let url = canonical_link(&summary.link);
            if !url.is_empty() {
                index.urls.entry(url).or_default().push(id);
            }
            let shape = Shape::new(
                &summary.address,
                &summary.complex,
                &summary.title,
                &summary.rooms,
                &summary.area,
            );
            if let Some(ref s) = shape {
                for kind in KINDS {
                    if !s.place(kind).is_empty() {
                        index
                            .groups
                            .entry(s.key(kind, s.bucket()))
                            .or_default()
                            .push(id);
                    }
                }
            }
            index.rows.push(Row { summary, shape });
        }
        index
    }

    fn find(&self, candidate: &Entry) -> Vec<DuplicateMatch> {
        let mut matches = Vec::new();
        let mut included = HashSet::new();
        let candidate_url = canonical_link(&candidate.link);
        let same_record =
            |row: &Row<'_>| !candidate.id.is_empty() && row.summary.id == candidate.id;
        let result = |row: &Row<'_>, reason: &str, exact: bool| DuplicateMatch {
            id: row.summary.id.clone(),
            title: row.summary.title.clone(),
            reason: reason.into(),
            exact,
        };
        if let Some(exact_rows) = self.urls.get(&candidate_url) {
            for &i in exact_rows {
                let row = &self.rows[i];
                if same_record(row) {
                    continue;
                }
                included.insert(i);
                matches.push(result(
                    row,
                    "Совпадает ссылка (без рекламных параметров).",
                    true,
                ));
                if matches.len() == MAX_MATCHES {
                    return matches;
                }
            }
        }
        let Some(shape) = Shape::new(
            &candidate.address,
            &candidate.complex,
            &candidate.title,
            &candidate.rooms,
            &candidate.area,
        ) else {
            return matches;
        };
        let bucket = shape.bucket();
        // Candidate lookup uses exact normalized identifiers + room count +
        // neighboring 1 m² buckets. No full rescan is needed for batch preview.
        for kind in KINDS {
            if shape.place(kind).is_empty() {
                continue;
            }
            for b in [bucket, bucket.saturating_sub(1), bucket.saturating_add(1)] {
                let Some(group) = self.groups.get(&shape.key(kind, b)) else {
                    continue;
                };
                for &i in group {
                    let row = &self.rows[i];
                    if included.contains(&i)
                        || same_record(row)
                        || !row.shape.as_ref().is_some_and(|s| shape.near(s, kind))
                    {
                        continue;
                    }
                    included.insert(i);
                    matches.push(result(row, Shape::reason(kind), false));
                    if matches.len() == MAX_MATCHES {
                        return matches;
                    }
                }
            }
        }
        matches
    }
}

pub fn find(candidate: &Entry, rows: &[Summary]) -> Vec<DuplicateMatch> {
    DuplicateIndex::new(rows).find(candidate)
}

pub fn find_batch(candidates: &[Entry], rows: &[Summary]) -> Vec<Vec<DuplicateMatch>> {
    let index = DuplicateIndex::new(rows);
    candidates
        .iter()
        .map(|candidate| index.find(candidate))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(e: &Entry) -> Summary {
        Summary {
            id: e.id.clone(),
            title: e.title.clone(),
            complex: e.complex.clone(),
            address: e.address.clone(),
            price: e.price.clone(),
            area: e.area.clone(),
            rooms: e.rooms.clone(),
            status: e.status.clone(),
            updated: e.updated.clone(),
            link: e.link.clone(),
            photo_count: 0,
            price_num: None,
            area_num: area_number(&e.area),
            tags: vec![],
            custom_fields: vec![],
            latitude: e.latitude,
            longitude: e.longitude,
            availability: e.availability.clone(),
            checked_at: e.checked_at.clone(),
            reminder_at: e.reminder_at.clone(),
            distance_km: None,
        }
    }

    fn candidate() -> Entry {
        Entry {
            title: "ЖК Зелёный парк — 2-комн.".into(),
            link: "https://example.test/flat?id=123&utm_source=search".into(),
            complex: "ЖК Зелёный парк".into(),
            address: "Москва, ул. Лесная, д. 12".into(),
            rooms: "2-комн.".into(),
            area: "50,2 м²".into(),
            ..Entry::default()
        }
    }

    #[test]
    fn canonicalization_removes_only_known_tracking() {
        assert_eq!(
            canonical_link("https://example.test/path?id=123&UTM_Source=ads&gclid=x"),
            canonical_link("https://example.test/path?id=123")
        );
        assert_ne!(
            canonical_link("https://example.test/path?id=123&utm_medium=email"),
            canonical_link("https://example.test/path?id=124&utm_medium=email")
        );
        assert_eq!(
            canonical_link("https://example.test/path?id=12&id=34&ref=abc&utm_listing=56&fbclid=z"),
            "https://example.test/path?id=12&id=34&ref=abc&utm_listing=56"
        );
        assert_ne!(
            canonical_link("https://example.test/#/listing/123?utm_source=x"),
            canonical_link("https://example.test/#/listing/124?utm_source=x")
        );
        assert_ne!(
            canonical_link("https://example.test/?id=12&id=34"),
            canonical_link("https://example.test/?id=34&id=12")
        );
        assert_eq!(
            canonical_link("https://example.test/a/?utm_source=email"),
            canonical_link("https://example.test/a")
        );
        assert_eq!(canonical_link("file:///C:/test"), "");
    }

    #[test]
    fn warnings_require_specific_identity_and_matching_shape() {
        let c = candidate();
        let row = |id: &str, area: &str, rooms: &str, address: &str, link: &str| {
            summary(&Entry {
                id: id.into(),
                area: area.into(),
                rooms: rooms.into(),
                address: address.into(),
                link: link.into(),
                ..c.clone()
            })
        };
        let rows = vec![
            row(
                "same-house",
                "50,5",
                "2",
                "москва, УЛ Лесная д 12",
                "https://other.test/1",
            ),
            row(
                "different-area",
                "55",
                "2",
                &c.address,
                "https://other.test/2",
            ),
            row(
                "different-rooms",
                "50,2",
                "3",
                &c.address,
                "https://other.test/3",
            ),
            row(
                "different-house",
                "50,2",
                "2",
                "Москва, ул. Лесная, д. 13",
                "https://other.test/4",
            ),
            row(
                "different-city",
                "50,2",
                "2",
                "Тверь",
                "https://other.test/4a",
            ),
            row("same-project", "50,1", "2", "", "https://other.test/5"),
            row(
                "exact-url",
                "",
                "",
                "",
                "https://example.test/flat?id=123&yclid=42",
            ),
            row(
                "bad-area",
                "50-51 м²",
                "2",
                &c.address,
                "https://other.test/6",
            ),
        ];
        let result = find(&c, &rows);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].id, "exact-url");
        assert!(result[0].exact);
        assert!(result.iter().any(|m| m.id == "same-house" && !m.exact));
        assert!(result.iter().any(|m| m.id == "same-project" && !m.exact));
        let own = Entry {
            id: "exact-url".into(),
            ..c
        };
        assert!(!find(&own, &rows).iter().any(|m| m.id == "exact-url"));
    }

    #[test]
    fn generic_title_or_missing_dimensions_not_enough() {
        let generic = Entry {
            title: "2-комнатная квартира".into(),
            address: "Москва".into(),
            rooms: "2".into(),
            area: "40".into(),
            ..Entry::default()
        };
        let row = summary(&Entry {
            id: "old".into(),
            ..generic.clone()
        });
        assert!(find(&generic, &[row]).is_empty());
        let generic_title = Entry {
            title: "Двушка в новом доме".into(),
            ..generic.clone()
        };
        let generic_row = summary(&Entry {
            id: "another".into(),
            ..generic_title.clone()
        });
        assert!(find(&generic_title, &[generic_row]).is_empty());
        let named = Entry {
            title: "ЖК Северный парк".into(),
            ..generic
        };
        let old = summary(&Entry {
            id: "old".into(),
            ..named.clone()
        });
        assert_eq!(find(&named, std::slice::from_ref(&old)).len(), 1);
        assert!(
            find(
                &Entry {
                    area: "".into(),
                    ..named.clone()
                },
                std::slice::from_ref(&old)
            )
            .is_empty()
        );
        assert!(
            find(
                &Entry {
                    rooms: "не указано".into(),
                    ..named
                },
                &[old]
            )
            .is_empty()
        );
    }

    #[test]
    fn indexed_batch_matches_single_and_caps_warnings() {
        let c = candidate();
        let rows: Vec<Summary> = (0..100)
            .map(|n| {
                summary(&Entry {
                    id: format!("old-{n}"),
                    ..c.clone()
                })
            })
            .collect();
        let blank = Entry::default();
        let results = find_batch(&[c.clone(), blank], &rows);
        assert_eq!(results[0], find(&c, &rows));
        assert_eq!(results[0].len(), MAX_MATCHES);
        assert!(results[0].iter().all(|m| m.exact));
        assert!(results[1].is_empty());
    }
}
