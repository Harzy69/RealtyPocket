use crate::model::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageReader, Limits, codecs::jpeg::JpegEncoder};
use scraper::{Html, Selector};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Cursor,
    net::{IpAddr, ToSocketAddrs},
    path::Path,
    time::Duration,
};
use url::Url;
fn clean(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200_000)
        .collect()
}
fn vstr(v: &Value) -> String {
    match v {
        Value::String(s) => clean(s),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn val(v: &Value, k: &str) -> String {
    vstr(&v[k])
}
fn first(list: &[String]) -> String {
    list.iter()
        .find(|x| !x.is_empty())
        .cloned()
        .unwrap_or_default()
}
fn select_one(doc: &Html, selector: &str) -> String {
    doc.select(&Selector::parse(selector).unwrap())
        .next()
        .map(|el| clean(&el.text().collect::<Vec<_>>().join(" ")))
        .unwrap_or_default()
}
fn types(v: &Value) -> Vec<String> {
    match v["@type"].as_array() {
        Some(a) => a.iter().map(vstr).collect(),
        None => vec![val(v, "@type")],
    }
}
fn has_type(v: &Value, want: &[&str]) -> bool {
    types(v).iter().any(|t| {
        let short = t.rsplit(['/', '#', ':']).next().unwrap_or(t);
        want.contains(&short)
    })
}
fn property(v: &Value) -> bool {
    has_type(
        v,
        &[
            "RealEstateListing",
            "Apartment",
            "House",
            "SingleFamilyResidence",
            "Accommodation",
            "Residence",
            "ApartmentComplex",
            "Room",
        ],
    ) || has_type(v, &["Product"]) && (!v["floorSize"].is_null() || !v["numberOfRooms"].is_null())
}
fn listing(v: &Value) -> bool {
    has_type(v, &["RealEstateListing"])
}
fn explicit_page(v: &Value, base: &Url) -> bool {
    let n = |s: &str| {
        base.join(s).ok().map(|mut u| {
            u.set_fragment(None);
            u
        })
    };
    let mut page = base.clone();
    page.set_fragment(None);
    ["url", "@id", "mainEntityOfPage"].iter().any(|k| {
        let s = first(&[vstr(&v[k]), val(&v[k], "@id"), val(&v[k], "url")]);
        !s.is_empty() && n(&s).as_ref() == Some(&page)
    })
}
fn graph_nodes<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    if let Some(a) = v.as_array() {
        for x in a {
            graph_nodes(x, out);
        }
    } else if v.is_object() {
        out.push(v);
        if let Some(g) = v.get("@graph") {
            graph_nodes(g, out);
        }
    }
}
fn resolve<'a>(v: &'a Value, nodes: &[&'a Value]) -> &'a Value {
    // A JSON-LD pointer often references a separate node in @graph.
    let id = first(&[vstr(v), val(v, "@id")]);
    if !id.is_empty() && (v.is_string() || v.as_object().is_some_and(|x| x.len() == 1)) {
        if let Some(found) = nodes
            .iter()
            .copied()
            .find(|x| val(x, "@id") == id && x.as_object().is_some_and(|x| x.len() > 1))
        {
            return found;
        }
    }
    v
}
fn entities<'a>(v: &'a Value, nodes: &[&'a Value]) -> Vec<&'a Value> {
    let v = resolve(v, nodes);
    if let Some(a) = v.as_array() {
        a.iter().map(|x| resolve(x, nodes)).collect()
    } else if v.is_object() {
        vec![v]
    } else {
        vec![]
    }
}
fn unique(values: impl IntoIterator<Item = String>) -> String {
    let values = values
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<std::collections::BTreeSet<_>>();
    if values.len() == 1 {
        values.into_iter().next().unwrap()
    } else {
        String::new()
    }
}
fn price_value(raw: &str, currency: &str) -> String {
    let raw = clean(raw);
    if raw.is_empty() || !raw.chars().any(|c| c.is_ascii_digit()) {
        return String::new();
    }
    // A range, minimum, per-unit or recurring payment is not a listing's total price.
    let lower = raw.to_lowercase();
    if lower.starts_with("от ")
        || lower.starts_with("до ")
        || lower.starts_with("from ")
        || lower.contains("–")
        || lower.contains("—")
        || lower.contains('-')
        || lower.contains('/')
        || lower.contains("м²")
        || lower.contains("м2")
        || lower.contains("мес")
        || lower.contains("per ")
        || lower.contains("month")
    {
        return String::new();
    }
    let currency = currency.trim().to_ascii_uppercase();
    match currency.as_str() {
        "" | "RUB" | "RUR" | "₽" => raw,
        // Keep explicit foreign currency rather than relabeling it as roubles.
        c if c.len() == 3 && c.chars().all(|x| x.is_ascii_uppercase()) => {
            if lower.contains(&c.to_lowercase()) || lower.contains('$') || lower.contains('€') {
                raw
            } else {
                format!("{raw} {c}")
            }
        }
        _ => String::new(),
    }
}
fn area_text(raw: &str) -> String {
    let v = clean(raw);
    let s = v.to_lowercase();
    if !v.chars().any(|c| c.is_ascii_digit())
        || [
            "sqft",
            "sq ft",
            "sq. ft",
            "ft²",
            "ft2",
            "square feet",
            "фут",
            "га",
            "acre",
            "–",
            "—",
            "-",
        ]
        .iter()
        .any(|x| s.contains(x))
        || s.starts_with("от ")
        || s.starts_with("до ")
    {
        String::new()
    } else {
        v
    }
}
fn rooms_value(raw: &str) -> String {
    let v = clean(raw);
    let s = v.to_lowercase();
    if s == "студия" || s == "studio" {
        return "Студия".into();
    }
    if !v.chars().any(|c| c.is_ascii_digit())
        || ["спальн", "bedroom", "–", "—", "/", "-", "от ", "до "]
            .iter()
            .any(|x| s.contains(x))
    {
        return String::new();
    }
    v
}
fn area_value(v: &Value) -> String {
    if !v.is_object() {
        return area_text(&vstr(v));
    }
    let unit = first(&[val(v, "unitCode"), val(v, "unitText")]).to_lowercase();
    if !unit.is_empty()
        && ![
            "mtk",
            "m2",
            "m²",
            "m^2",
            "sqm",
            "sq m",
            "square meter",
            "square metre",
            "square meters",
            "square metres",
            "м²",
            "м2",
            "кв. м",
            "кв.м",
            "кв м",
        ]
        .contains(&unit.as_str())
    {
        return String::new();
    }
    area_text(&val(v, "value"))
}
fn address_value(v: &Value) -> String {
    if !v.is_object() {
        return vstr(v);
    }
    [val(v, "addressLocality"), val(v, "streetAddress")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}
fn image_url(v: &Value) -> String {
    if v.is_string() {
        return vstr(v);
    }
    if let Some(a) = v.as_array() {
        return a
            .iter()
            .map(image_url)
            .find(|s| !s.is_empty())
            .unwrap_or_default();
    }
    first(&[val(v, "contentUrl"), val(v, "url")])
}
fn prop_value(v: &Value, names: &[&str], area: bool) -> String {
    let list = if let Some(a) = v["additionalProperty"].as_array() {
        a.iter().collect::<Vec<_>>()
    } else {
        vec![&v["additionalProperty"]]
    };
    unique(list.into_iter().filter_map(|x| {
        let n = val(x, "name").to_lowercase();
        names.contains(&n.as_str()).then(|| {
            if area {
                if x["value"].is_object() {
                    area_value(&x["value"])
                } else {
                    area_value(x)
                }
            } else {
                val(x, "value")
            }
        })
    }))
}
fn offer_price(v: &Value, nodes: &[&Value]) -> String {
    let direct = price_value(&val(v, "price"), &val(v, "priceCurrency"));
    if !direct.is_empty() {
        return direct;
    }
    let values = entities(&v["offers"], nodes)
        .into_iter()
        .filter(|o| !has_type(o, &["AggregateOffer"]))
        .map(|o| {
            let currency = val(o, "priceCurrency");
            let p = price_value(&val(o, "price"), &currency);
            if !p.is_empty() {
                return p;
            }
            unique(
                entities(&o["priceSpecification"], nodes)
                    .into_iter()
                    .filter(|s| {
                        !has_type(s, &["UnitPriceSpecification"])
                            && s["unitCode"].is_null()
                            && s["billingDuration"].is_null()
                    })
                    .map(|s| {
                        price_value(
                            &val(s, "price"),
                            &first(&[val(s, "priceCurrency"), currency.clone()]),
                        )
                    }),
            )
        });
    unique(values)
}
fn choose_property<'a>(nodes: &[&'a Value], base: &Url) -> Option<&'a Value> {
    let direct: Vec<_> = nodes
        .iter()
        .copied()
        .filter(|v| {
            if !property(v) {
                return false;
            }
            // An explicitly separate listing URL is not the page we were asked to import.
            // Query differences are allowed here only for the same path (tracking parameters are common).
            let u = val(v, "url");
            u.is_empty()
                || base.join(&u).ok().is_some_and(|url| {
                    url.origin() == base.origin()
                        && url.path().trim_end_matches('/') == base.path().trim_end_matches('/')
                })
        })
        .collect();
    // Prefer a page's declared main entity, even when other graph nodes advertise related properties.
    let main: Vec<_> = nodes
        .iter()
        .copied()
        .filter(|x| {
            has_type(x, &["WebPage", "ItemPage"]) && (explicit_page(x, base) || x["url"].is_null())
        })
        .flat_map(|x| entities(&x["mainEntity"], nodes))
        .filter(|x| property(x))
        .collect();
    let choose = |xs: Vec<&'a Value>| {
        let mut distinct: Vec<&Value> = Vec::new();
        for x in xs {
            if !distinct.iter().any(|a| std::ptr::eq(*a, x) || *a == x) {
                distinct.push(x);
            }
        }
        match distinct.as_slice() {
            [x] => Some(*x),
            _ => None,
        }
    };
    if let Some(v) = choose(main) {
        return Some(v);
    }
    let matching: Vec<_> = direct
        .iter()
        .copied()
        .filter(|v| explicit_page(v, base))
        .collect();
    let pool = if matching.is_empty() {
        &direct
    } else {
        &matching
    };
    if let Some(v) = choose(pool.iter().copied().filter(|v| listing(v)).collect()) {
        return Some(v);
    }
    choose(pool.to_vec())
}
fn fill_json(e: &mut Entry, img: &mut String, v: &Value, nodes: &[&Value]) {
    let mut selected = vec![v];
    if listing(v) {
        // A listing wrapper may hold its actual apartment and price on separate entities.
        let nested = ["mainEntity", "about", "itemOffered"]
            .iter()
            .flat_map(|k| entities(&v[k], nodes))
            .chain(
                entities(&v["offers"], nodes)
                    .into_iter()
                    .flat_map(|o| entities(&o["itemOffered"], nodes)),
            )
            .filter(|x| property(x) && !listing(x))
            .collect::<Vec<_>>();
        let mut distinct = nested;
        distinct.dedup_by(|a, b| std::ptr::eq(*a, *b) || *a == *b);
        if let [one] = distinct.as_slice() {
            selected.push(*one);
        }
    }
    let across =
        |f: &dyn Fn(&Value) -> String| first(&selected.iter().map(|x| f(x)).collect::<Vec<_>>());
    e.title = first(&[across(&|x| val(x, "name")), e.title.clone()]);
    e.description = first(&[across(&|x| val(x, "description")), e.description.clone()]);
    e.price = first(&[across(&|x| offer_price(x, nodes)), e.price.clone()]);
    // A bedroom count is not necessarily the total room count.
    e.rooms = first(&[
        across(&|x| {
            first(&[
                rooms_value(&val(x, "numberOfRooms")),
                rooms_value(&prop_value(
                    x,
                    &["количество комнат", "комнаты", "rooms", "room count"],
                    false,
                )),
            ])
        }),
        e.rooms.clone(),
    ]);
    e.area = first(&[
        across(&|x| {
            first(&[
                area_value(&x["floorSize"]),
                prop_value(
                    x,
                    &["общая площадь", "total area", "floor area", "floor size"],
                    true,
                ),
            ])
        }),
        e.area.clone(),
    ]);
    e.address = first(&[
        across(&|x| address_value(resolve(&x["address"], nodes))),
        e.address.clone(),
    ]);
    e.complex = first(&[
        across(&|x| {
            let container = resolve(&x["containedInPlace"], nodes);
            first(&[
                prop_value(
                    x,
                    &[
                        "жилой комплекс",
                        "жк",
                        "residential complex",
                        "apartment complex",
                    ],
                    false,
                ),
                if has_type(container, &["ApartmentComplex"]) {
                    val(container, "name")
                } else {
                    String::new()
                },
            ])
        }),
        e.complex.clone(),
    ]);
    *img = first(&[across(&|x| image_url(&x["image"])), img.clone()]);
}
fn semantic(el: scraper::ElementRef<'_>, name: &str) -> String {
    let selector = Selector::parse(&format!("[itemprop~=\"{name}\"]")).unwrap();
    unique(el.select(&selector).map(|child| {
        let attrs = child.value();
        clean(
            &attrs
                .attr("content")
                .or_else(|| attrs.attr("value"))
                .map(str::to_owned)
                .unwrap_or_else(|| child.text().collect::<Vec<_>>().join(" ")),
        )
    }))
}
fn fill_semantic(e: &mut Entry, doc: &Html) {
    // Only read properties within one explicitly typed listing scope. Never scrape arbitrary prices
    // anywhere in the page or text such as mortgage payment / related listings.
    let selector = Selector::parse("[itemscope][itemtype]").unwrap();
    let scopes: Vec<_> = doc
        .select(&selector)
        .filter(|el| {
            el.value()
                .attr("itemtype")
                .unwrap_or("")
                .split_whitespace()
                .any(|t| {
                    [
                        "RealEstateListing",
                        "Apartment",
                        "House",
                        "SingleFamilyResidence",
                        "Accommodation",
                        "Residence",
                        "ApartmentComplex",
                        "Room",
                    ]
                    .contains(&t.rsplit('/').next().unwrap_or(t))
                })
        })
        .collect();
    let main: Vec<_> = scopes
        .iter()
        .copied()
        .filter(|el| {
            el.value()
                .attr("itemprop")
                .unwrap_or("")
                .split_whitespace()
                .any(|x| x == "mainEntity")
        })
        .collect();
    let chosen = match (main.as_slice(), scopes.as_slice()) {
        ([one], _) | (_, [one]) => Some(*one),
        _ => None,
    };
    if let Some(scope) = chosen {
        e.title = first(&[e.title.clone(), semantic(scope, "name")]);
        e.description = first(&[e.description.clone(), semantic(scope, "description")]);
        e.price = first(&[
            e.price.clone(),
            price_value(&semantic(scope, "price"), &semantic(scope, "priceCurrency")),
        ]);
        let floor = Selector::parse("[itemprop~='floorSize']").unwrap();
        let area = unique(scope.select(&floor).map(|el| {
            let unit = first(&[semantic(el, "unitCode"), semantic(el, "unitText")]);
            let value = first(&[
                semantic(el, "value"),
                clean(el.value().attr("content").unwrap_or("")),
            ]);
            if value.is_empty() {
                if unit.is_empty() {
                    area_text(&el.text().collect::<Vec<_>>().join(" "))
                } else {
                    String::new()
                }
            } else {
                area_value(&serde_json::json!({"value":value,"unitText":unit}))
            }
        }));
        e.area = first(&[e.area.clone(), area]);
        e.rooms = first(&[
            e.rooms.clone(),
            rooms_value(&semantic(scope, "numberOfRooms")),
        ]);
        e.address = first(&[
            e.address.clone(),
            [
                semantic(scope, "addressLocality"),
                semantic(scope, "streetAddress"),
            ]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        ]);
    }
}
pub fn parse(html: &str, url: &str) -> Rp<(Entry, String)> {
    let base = checked_url(url)?;
    let doc = Html::parse_document(html);
    let mut meta = BTreeMap::<String, Vec<String>>::new();
    // Social metadata is page-level. Ignore product meta from arbitrary related items in body.
    for node in doc.select(&Selector::parse("head meta").unwrap()) {
        let attrs = node.value();
        let key = attrs
            .attr("property")
            .or_else(|| attrs.attr("name"))
            .or_else(|| attrs.attr("itemprop"))
            .unwrap_or("")
            .to_lowercase();
        let value = clean(attrs.attr("content").unwrap_or(""));
        if !key.is_empty() && !value.is_empty() {
            meta.entry(key).or_default().push(value);
        }
    }
    let m = |k: &str| unique(meta.get(k).into_iter().flatten().cloned());
    let mut e = Entry {
        link: url.into(),
        title: first(&[
            m("og:title"),
            m("twitter:title"),
            select_one(&doc, "h1"),
            select_one(&doc, "title"),
        ]),
        description: first(&[m("og:description"), m("description")]),
        price: price_value(
            &first(&[m("product:price:amount"), m("og:price:amount"), m("price")]),
            &first(&[
                m("product:price:currency"),
                m("og:price:currency"),
                m("pricecurrency"),
            ]),
        ),
        status: "Новый".into(),
        ..Entry::default()
    };
    let first_meta = |k: &str| {
        meta.get(k)
            .and_then(|v| v.first())
            .cloned()
            .unwrap_or_default()
    };
    let mut img = first(&[
        first_meta("og:image:secure_url"),
        first_meta("og:image"),
        first_meta("twitter:image"),
    ]);
    let trees: Vec<Value> = doc
        .select(&Selector::parse("script[type='application/ld+json']").unwrap())
        .filter_map(|script| {
            let input = script.text().collect::<Vec<_>>().join("");
            serde_json::from_str::<Value>(input.trim_start_matches('\u{feff}').trim()).ok()
        })
        .collect();
    let mut nodes = Vec::new();
    for tree in &trees {
        graph_nodes(tree, &mut nodes);
    }
    if let Some(node) = choose_property(&nodes, &base) {
        fill_json(&mut e, &mut img, node, &nodes);
    }
    fill_semantic(&mut e, &doc);
    let img = if img.is_empty() {
        String::new()
    } else {
        base.join(&img)
            .ok()
            .and_then(|u| checked_url(u.as_str()).ok())
            .map(|u| u.to_string())
            .unwrap_or_default()
    };
    Ok((e, img))
}

pub fn capture(text: &str) -> Rp<Entry> {
    if text.len() > 800_000 {
        return Err("Скопированные данные слишком велики.".into());
    }
    let body = text
        .strip_prefix("RealtyPocket/2\n")
        .or_else(|| text.strip_prefix("RealtyPocket/2\r\n"))
        .ok_or("Сначала скопируйте объект расширением RealtyPocket в браузере.")?;
    let p: Value = serde_json::from_str(body).map_err(err)?;
    let url = val(&p, "url");
    checked_url(&url)?;
    let html = p["metadata"].as_str().unwrap_or("");
    let (mut e, _) = parse(html, &url)?;
    e.title = first(&[e.title, val(&p, "heading"), val(&p, "title")]);
    let visible_currency = val(&p, "priceCurrency");
    let visible_price = val(&p, "price");
    // A bare DOM price must not erase a foreign currency already indicated by metadata.
    let metadata_foreign = e.price.split_whitespace().last().is_some_and(|word| {
        word.len() == 3
            && word.chars().all(|c| c.is_ascii_uppercase())
            && !["RUB", "RUR"].contains(&word)
    }) || e.price.contains(['$', '€', '£']);
    if !metadata_foreign
        || !visible_currency.is_empty()
        || visible_price.contains(['₽', '$', '€', '£'])
    {
        e.price = first(&[price_value(&visible_price, &visible_currency), e.price]);
    }
    e.address = first(&[val(&p, "address"), e.address]);
    e.area = first(&[area_text(&val(&p, "area")), e.area]);
    e.rooms = first(&[rooms_value(&val(&p, "rooms")), e.rooms]);
    e.complex = first(&[val(&p, "complex"), e.complex]);
    Ok(e)
}
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_multicast()
                || a.is_unspecified()
                || a.is_broadcast()
                || o[0] == 0
                || o[0] >= 224
                || o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(a) => {
            if let Some(v) = a.to_ipv4_mapped() {
                return public(IpAddr::V4(v));
            }
            !(a.is_loopback()
                || a.is_unspecified()
                || a.is_multicast()
                || a.is_unique_local()
                || a.is_unicast_link_local())
        }
    }
}
fn public_url(url: &Url) -> Rp<()> {
    let host = url.host_str().ok_or("Некорректный адрес.")?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".local") {
        return Err("Импорт поддерживает только публичные HTTP/HTTPS-страницы.".into());
    }
    let port = url.port_or_known_default().ok_or("Некорректный порт.")?;
    let resolved = (host.trim_matches(['[', ']']), port)
        .to_socket_addrs()
        .map_err(|_| "Не удалось найти сайт.")?
        .collect::<Vec<_>>();
    if resolved.is_empty() || resolved.iter().any(|a| !public(a.ip())) {
        return Err("Импорт локальных и частных адресов отключён.".into());
    }
    Ok(())
}
fn download(url: &str, max: u64) -> Rp<(Vec<u8>, String, String)> {
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = cfg.into();
    let mut current = checked_url(url)?;
    for _ in 0..=4 {
        public_url(&current)?;
        let mut response = agent
            .get(current.as_str())
            .header("User-Agent", "RealtyPocket/5.0")
            .call()
            .map_err(|e| format!("Страница недоступна: {e}"))?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            let next = response
                .headers()
                .get("Location")
                .and_then(|x| x.to_str().ok())
                .ok_or("Некорректное перенаправление.")?;
            current = checked_url(current.join(next).map_err(err)?.as_str())?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!(
                "Сайт вернул HTTP {status}. Используйте браузерное расширение или заполните карточку вручную."
            ));
        }
        let content = response
            .headers()
            .get("Content-Type")
            .and_then(|x| x.to_str().ok())
            .unwrap_or("")
            .to_string();
        let raw = response
            .body_mut()
            .with_config()
            .limit(max)
            .read_to_vec()
            .map_err(|e| format!("Не удалось прочитать страницу: {e}"))?;
        return Ok((raw, content, current.to_string()));
    }
    Err("Слишком много перенаправлений.".into())
}
pub fn fetch(url: &str) -> Rp<Entry> {
    let (bytes, content, final_url) = download(url, 3 * 1024 * 1024)?;
    if !content.is_empty()
        && !content.to_lowercase().contains("html")
        && !content.to_lowercase().contains("text")
    {
        return Err("Ссылка не ведёт на HTML-страницу.".into());
    }
    let encoding = content
        .split(';')
        .find_map(|p| p.trim().strip_prefix("charset="))
        .map(|s| s.trim_matches(['"', '\'']).to_ascii_lowercase());
    let encoder = encoding
        .as_deref()
        .and_then(|x| encoding_rs::Encoding::for_label(x.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    let (html, _, _) = encoder.decode(&bytes);
    let html = html.into_owned();
    let (mut e, img) = parse(&html, &final_url)?;
    e.link = url.into();
    if !img.is_empty() {
        if let Ok((raw, ct, _)) = download(&img, 4 * 1024 * 1024) {
            if ct.is_empty() || ct.starts_with("image/") {
                if let Ok(p) = thumbnail(&raw, "Фото") {
                    e.photos.push(p)
                }
            }
        }
    }
    Ok(e)
}
pub fn thumbnail(raw: &[u8], kind: &str) -> Rp<Photo> {
    if raw.len() > 12 * 1024 * 1024 {
        return Err("Максимум 12 МБ на изображение.".into());
    }
    let (w, h) = if kind == "Планировка" {
        (1400, 1100)
    } else if kind == "Фото" {
        (800, 600)
    } else {
        return Err("Неверный тип изображения.".into());
    };
    let mut reader = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(10000);
    limits.max_image_height = Some(10000);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| "Не удалось открыть изображение.".to_string())?
        .thumbnail(w, h);
    let rgba = image.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as u32;
        rgb.put_pixel(
            x,
            y,
            image::Rgb([
                ((p[0] as u32 * a + 255 * (255 - a)) / 255) as u8,
                ((p[1] as u32 * a + 255 * (255 - a)) / 255) as u8,
                ((p[2] as u32 * a + 255 * (255 - a)) / 255) as u8,
            ]),
        );
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 90)
        .encode_image(&rgb)
        .map_err(err)?;
    Ok(Photo {
        kind: kind.into(),
        data: STANDARD.encode(out),
    })
}
pub fn file_photo(path: &Path, kind: &str) -> Rp<Photo> {
    if std::fs::metadata(path).map_err(err)?.len() > 12 * 1024 * 1024 {
        return Err("Максимум 12 МБ.".into());
    }
    thumbnail(&std::fs::read(path).map_err(err)?, kind)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "live public HTTP smoke test"]
    fn live_http() {
        let entry = fetch("https://example.com/").unwrap();
        assert!(!entry.title.is_empty());
        assert!(entry.price.is_empty());
        assert!(entry.area.is_empty());
    }
    #[test]
    fn captures_and_metadata() {
        let html = r#"<meta property="og:title" content="ЖК Старый"><meta property="og:image" content="/photo.jpg"><script type="application/ld+json">{"@type":"Apartment","name":"ЖК Новый","offers":{"@type":"Offer","price":"10500000"},"floorSize":{"value":39.8},"numberOfRooms":2,"address":{"addressLocality":"Москва","streetAddress":"ул. тест"}}</script>"#;
        let (e, image) = parse(html, "https://example.invalid/listing").unwrap();
        assert_eq!(e.title, "ЖК Новый");
        assert_eq!(e.price, "10500000");
        assert_eq!(e.area, "39.8");
        assert_eq!(e.rooms, "2");
        assert_eq!(image, "https://example.invalid/photo.jpg");
        let p = serde_json::json!({"url":"https://example.invalid/listing","metadata":html,"price":"11 млн","heading":"test"});
        assert_eq!(
            capture(&format!("RealtyPocket/2\n{}", p)).unwrap().price,
            "11 млн"
        );
        assert!(capture("bad").is_err());
        assert!(checked_url("file:///C:/test").is_err());
        assert!(!public("127.0.0.1".parse().unwrap()));
    }
    #[test]
    fn resolves_listing_graph_without_mixing_recommendations() {
        let html = r##"<html><head><meta property="og:title" content="Продажа"><script type="application/ld+json">
          {"@graph":[
            {"@type":"Apartment","name":"Реклама","url":"https://example.invalid/related","offers":{"@type":"Offer","price":"3000000"}},
            {"@type":"ItemPage","url":"https://example.invalid/chosen","mainEntity":{"@id":"#listing"}},
            {"@type":"RealEstateListing","@id":"#listing","name":"2-комнатная квартира","about":{"@id":"#flat"},"offers":{"@id":"#offer"}},
            {"@type":"Apartment","@id":"#flat","floorSize":{"@type":"QuantitativeValue","value":"54.2","unitCode":"MTK"},"numberOfRooms":2,"address":{"@id":"#address"},"additionalProperty":[{"name":"Жилой комплекс","value":"Лунный сад"}],"image":[{"contentUrl":"/apartment.jpg"}]},
            {"@type":"Offer","@id":"#offer","price":"12950000","priceCurrency":"RUB"},
            {"@type":"PostalAddress","@id":"#address","addressLocality":"Москва","streetAddress":"Тестовая ул., 1"}
          ]}
        </script></head></html>"##;
        let (e, image) = parse(html, "https://example.invalid/chosen").unwrap();
        assert_eq!(e.title, "2-комнатная квартира");
        assert_eq!(e.price, "12950000");
        assert_eq!(e.area, "54.2");
        assert_eq!(e.rooms, "2");
        assert_eq!(e.address, "Москва, Тестовая ул., 1");
        assert_eq!(e.complex, "Лунный сад");
        assert_eq!(image, "https://example.invalid/apartment.jpg");
        let p = serde_json::json!({"url":"https://example.invalid/chosen","metadata":html});
        assert_eq!(
            capture(&format!("RealtyPocket/2\n{p}")).unwrap().complex,
            "Лунный сад"
        );
    }
    #[test]
    fn rejects_ambiguous_offers_and_unrelated_properties() {
        let list = r#"<h1>Каталог</h1><script type="application/ld+json">
        [{"@type":"Apartment","name":"A","offers":{"price":"5"}},{"@type":"Apartment","name":"B","offers":{"price":"9"}}]
        </script>"#;
        let (e, _) = parse(list, "https://example.invalid/list").unwrap();
        assert_eq!(e.title, "Каталог");
        assert!(e.price.is_empty());
        let item_list = r#"<h1>Каталог</h1><script type="application/ld+json">{"@type":"ItemList","itemListElement":[{"item":{"@type":"Apartment","name":"A","price":"9"}}]}</script>"#;
        assert!(
            parse(item_list, "https://example.invalid/list")
                .unwrap()
                .0
                .price
                .is_empty()
        );
        let many = r#"<script type="application/ld+json">
        {"@type":"Apartment","name":"A","offers":[{"@type":"Offer","price":"5"},{"@type":"Offer","price":"9"}],
        "numberOfBedrooms":2,"floorSize":{"value":900,"unitCode":"FTK"}}</script>"#;
        let e = parse(many, "https://example.invalid/flat").unwrap().0;
        assert!(e.price.is_empty());
        assert!(e.rooms.is_empty());
        assert!(e.area.is_empty());
        let aggregate = r#"<script type="application/ld+json">
        {"@type":"Apartment","name":"A","offers":{"@type":"AggregateOffer","lowPrice":"5","highPrice":"9"}}</script>"#;
        assert!(
            parse(aggregate, "https://example.invalid/flat")
                .unwrap()
                .0
                .price
                .is_empty()
        );
        let related = r#"<h1>Квартира</h1><script type="application/ld+json">{"@type":"Apartment","name":"Реклама","url":"https://example.invalid/related","offers":{"price":"9000"}}</script>"#;
        assert!(
            parse(related, "https://example.invalid/flat")
                .unwrap()
                .0
                .price
                .is_empty()
        );
        let other_product = r#"<script type="application/ld+json">{"@type":"Product","name":"Кресло","offers":{"price":"9000"}}</script><h1>Квартира</h1>"#;
        assert!(
            parse(other_product, "https://example.invalid/flat")
                .unwrap()
                .0
                .price
                .is_empty()
        );
        assert_eq!(price_value("10 000 ₽ / м²", ""), "");
        assert_eq!(price_value("от 5 млн", ""), "");
        assert_eq!(price_value("100000", "GBP"), "100000 GBP");
        assert!(area_text("900 sq ft").is_empty());
    }
    #[test]
    fn parses_scoped_microdata_only() {
        let html = r#"<html><body>
          <div itemscope itemtype="https://schema.org/Apartment">
            <h1 itemprop="name">Тестовая квартира</h1>
            <div itemprop="floorSize" itemscope itemtype="https://schema.org/QuantitativeValue"><meta itemprop="value" content="41.5"><meta itemprop="unitCode" content="MTK"></div>
            <meta itemprop="numberOfRooms" content="1">
            <div itemprop="offers" itemscope itemtype="https://schema.org/Offer"><meta itemprop="price" content="8000000"><meta itemprop="priceCurrency" content="RUB"></div>
            <div itemprop="address"><span itemprop="addressLocality">Москва</span><span itemprop="streetAddress">Тестовая ул.</span></div>
          </div>
          <footer><meta itemprop="price" content="1200"></footer>
        </body></html>"#;
        let (e, _) = parse(html, "https://example.invalid/flat").unwrap();
        assert_eq!(e.price, "8000000");
        assert_eq!(e.area, "41.5");
        assert_eq!(e.rooms, "1");
        assert_eq!(e.address, "Москва, Тестовая ул.");
        let body_only = r#"<html><body><h1>Каталог</h1><div itemprop="price">1000</div><meta itemprop="price" content="1000"></body></html>"#;
        assert!(
            parse(body_only, "https://example.invalid/list")
                .unwrap()
                .0
                .price
                .is_empty()
        );
    }

    #[test]
    fn photo() {
        let img = image::DynamicImage::new_rgb8(30, 40);
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let p = thumbnail(buf.get_ref(), "Планировка").unwrap();
        assert_eq!(p.kind, "Планировка");
        assert!(STANDARD.decode(p.data).unwrap().starts_with(&[0xFF, 0xD8]));
        assert!(thumbnail(b"invalid", "Фото").is_err());
    }
}
