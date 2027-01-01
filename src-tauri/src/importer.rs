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
fn property(v: &Value) -> bool {
    let types = if let Some(a) = v["@type"].as_array() {
        a.iter().map(vstr).collect::<Vec<_>>()
    } else {
        vec![val(v, "@type")]
    };
    types.iter().any(|t| {
        [
            "RealEstateListing",
            "Apartment",
            "House",
            "SingleFamilyResidence",
            "Accommodation",
            "Residence",
            "Product",
        ]
        .contains(&t.rsplit('/').next().unwrap_or(t))
    })
}
fn find<'a>(v: &'a Value, p: fn(&Value) -> bool) -> Option<&'a Value> {
    if p(v) {
        return Some(v);
    }
    match v {
        Value::Object(m) => m.values().find_map(|x| find(x, p)),
        Value::Array(a) => a.iter().find_map(|x| find(x, p)),
        _ => None,
    }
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
pub fn parse(html: &str, url: &str) -> Rp<(Entry, String)> {
    let base = checked_url(url)?;
    let doc = Html::parse_document(html);
    let mut meta = BTreeMap::new();
    for node in doc.select(&Selector::parse("meta").unwrap()) {
        let attrs = node.value();
        let key = attrs
            .attr("property")
            .or_else(|| attrs.attr("name"))
            .or_else(|| attrs.attr("itemprop"))
            .unwrap_or("")
            .to_lowercase();
        let value = clean(attrs.attr("content").unwrap_or(""));
        if !key.is_empty() && !value.is_empty() {
            meta.entry(key).or_insert(value);
        }
    }
    let m = |k: &str| meta.get(k).cloned().unwrap_or_default();
    let mut e = Entry {
        link: url.into(),
        title: first(&[
            m("og:title"),
            m("twitter:title"),
            select_one(&doc, "title"),
            select_one(&doc, "h1"),
        ]),
        description: first(&[m("og:description"), m("description")]),
        price: first(&[m("product:price:amount"), m("og:price:amount"), m("price")]),
        status: "Новый".into(),
        ..Entry::default()
    };
    let mut img = first(&[m("og:image"), m("twitter:image")]);
    for script in doc.select(&Selector::parse("script[type='application/ld+json']").unwrap()) {
        let input = script.text().collect::<Vec<_>>().join("");
        if let Ok(tree) = serde_json::from_str::<Value>(&input) {
            if let Some(node) = find(&tree, property) {
                e.title = first(&[val(node, "name"), e.title]);
                e.description = first(&[val(node, "description"), e.description]);
                e.price = first(&[val(node, "price"), e.price]);
                if let Some(offer) = find(&node["offers"], |x| !val(x, "price").is_empty()) {
                    e.price = first(&[val(offer, "price"), e.price]);
                }
                e.rooms = first(&[val(node, "numberOfRooms"), val(node, "numberOfBedrooms")]);
                e.area = first(&[val(&node["floorSize"], "value"), vstr(&node["floorSize"])]);
                let a = &node["address"];
                e.address = if a.is_object() {
                    [val(a, "addressLocality"), val(a, "streetAddress")]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    vstr(a)
                };
                img = first(&[image_url(&node["image"]), img]);
                break;
            }
        }
    }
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
    e.price = first(&[val(&p, "price"), e.price]);
    e.address = first(&[val(&p, "address"), e.address]);
    e.area = first(&[val(&p, "area"), e.area]);
    e.rooms = first(&[val(&p, "rooms"), e.rooms]);
    e.complex = val(&p, "complex");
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
            .header("User-Agent", "RealtyPocket/4.0")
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
