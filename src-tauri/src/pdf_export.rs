//! Local, offline PDF presentations. Fonts are embedded as Unicode CID fonts,
//! and raster assets are re-encoded to bounded JPEG XObjects. No external PDF
//! program, HTML renderer, network request, script, or remotely loaded image.
use crate::model::{Entry, Rp, area_number, checked_url, err, number};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageReader, Limits, codecs::jpeg::JpegEncoder};
use pdf_writer::{
    Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr,
    types::{ActionType, AnnotationType, CidFontType, FontFlags, SystemInfo, UnicodeCmap},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Cursor, Read, Write},
    path::Path,
};
use ttf_parser::Face;

pub const MAX_PROPERTIES: usize = 25;
const MAX_IMAGES: usize = 100;
const MAX_PAGES: usize = 70;
const MAX_SOURCE_IMAGE: usize = 12 * 1024 * 1024;
const MAX_ENCODED_IMAGE: usize = 700 * 1024;
const MAX_ENCODED_TOTAL: usize = 28 * 1024 * 1024;
const MAX_PDF_BYTES: usize = 36 * 1024 * 1024;
const W: f32 = 595.0;
const H: f32 = 842.0;
const M: f32 = 42.0;
const CW: f32 = W - M * 2.0;
const REGULAR: &[u8] = include_bytes!("../fonts/regular.ttf");
const BOLD: &[u8] = include_bytes!("../fonts/bold.ttf");

#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PdfOptions {
    pub title: String,
    pub subtitle: String,
    pub design: String,
    pub include_notes: bool,
    pub logo_path: Option<String>,
}
impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            title: "Подборка недвижимости".into(),
            subtitle: String::new(),
            design: "light".into(),
            include_notes: false,
            logo_path: None,
        }
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfReport {
    pub properties: usize,
    pub pages: usize,
    pub photos: usize,
    pub plans: usize,
    /// Corrupt, unsupported, or individually too-large source images.
    pub skipped_images: usize,
    /// Images deliberately left out due to the global count or byte budget.
    pub omitted_images: usize,
    /// Text boxes where source text exceeded the presentation's layout.
    pub truncated_texts: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageKind {
    Photo,
    Plan,
}
impl ImageKind {
    fn label(self) -> &'static str {
        match self {
            Self::Photo => "Фотография",
            Self::Plan => "Планировка",
        }
    }
}
struct ImageSource<'a> {
    kind: ImageKind,
    data: &'a str,
}
struct EncodedImage {
    jpeg: Vec<u8>,
    width: u32,
    height: u32,
}
struct PreparedImage {
    kind: ImageKind,
    image: EncodedImage,
}
struct PreparedProperty<'a> {
    entry: &'a Entry,
    images: Vec<PreparedImage>,
}
impl PreparedProperty<'_> {
    fn page_count(&self) -> usize {
        let photo = self.images.iter().any(|i| i.kind == ImageKind::Photo) as usize;
        let plan = self.images.iter().any(|i| i.kind == ImageKind::Plan) as usize;
        1 + self.images.len().saturating_sub(photo + plan).div_ceil(4)
    }
}

#[derive(Clone, Copy)]
struct Color(f32, f32, f32);
impl Color {
    fn hex(v: u32) -> Self {
        Self(
            ((v >> 16) & 255) as f32 / 255.0,
            ((v >> 8) & 255) as f32 / 255.0,
            (v & 255) as f32 / 255.0,
        )
    }
}
#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    paper: Color,
    image_bg: Color,
    ink: Color,
    muted: Color,
    line: Color,
    accent: Color,
    on_accent: Color,
}
fn palette(design: &str) -> Rp<Palette> {
    let c = Color::hex;
    Ok(match design {
        "light" => Palette {
            bg: c(0xffffff),
            paper: c(0xf1f5fb),
            image_bg: c(0xffffff),
            ink: c(0x17243a),
            muted: c(0x546278),
            line: c(0xd9e2ef),
            accent: c(0x2563eb),
            on_accent: c(0xffffff),
        },
        "premium" => Palette {
            bg: c(0xf9f6ef),
            paper: c(0xeee7d9),
            image_bg: c(0xffffff),
            ink: c(0x242c38),
            muted: c(0x655d50),
            line: c(0xd8c9af),
            accent: c(0x896326),
            on_accent: c(0xffffff),
        },
        "dark" => Palette {
            bg: c(0x121c2c),
            paper: c(0x202e41),
            image_bg: c(0xffffff),
            ink: c(0xf4f7fb),
            muted: c(0xbdc9dc),
            line: c(0x42546d),
            accent: c(0x92c4fa),
            on_accent: c(0x121c2c),
        },
        _ => return Err("Неизвестный дизайн PDF.".into()),
    })
}

fn local_path(path: &Path) -> bool {
    // Refuse UNC/network paths. The selected file must be a local artefact.
    let s = path.to_string_lossy();
    !s.starts_with("\\\\") && !s.starts_with("//") && !s.contains("://")
}
fn read_bounded(path: &Path, max: usize) -> Rp<Vec<u8>> {
    if !local_path(path) {
        return Err("Выберите локальный файл, а не сетевой путь.".into());
    }
    let file = File::open(path).map_err(err)?;
    if file.metadata().map_err(err)?.len() > max as u64 {
        return Err("Файл изображения слишком большой.".into());
    }
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > max {
        return Err("Файл изображения слишком большой.".into());
    }
    Ok(bytes)
}
fn encode_image(raw: &[u8], max_w: u32, max_h: u32, logo: bool) -> Rp<EncodedImage> {
    if raw.len() > MAX_SOURCE_IMAGE || raw.is_empty() {
        return Err("Недопустимый размер изображения.".into());
    }
    let mut reader = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(err)?;
    if logo
        && !matches!(
            reader.format(),
            Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
        )
    {
        return Err("Логотип должен быть настоящим JPG или PNG.".into());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(6500);
    limits.max_image_height = Some(6500);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let resized = reader
        .decode()
        .map_err(|_| "Не удалось открыть изображение.".to_string())?
        .thumbnail(max_w, max_h)
        .to_rgba8();
    let (width, height) = resized.dimensions();
    if width == 0 || height == 0 {
        return Err("Пустое изображение.".into());
    }
    // A white canvas preserves transparency in both light and dark presentations.
    let mut rgb = image::RgbImage::new(width, height);
    for (x, y, p) in resized.enumerate_pixels() {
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
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 86)
        .encode_image(&rgb)
        .map_err(err)?;
    if jpeg.len() > MAX_ENCODED_IMAGE {
        jpeg.clear();
        JpegEncoder::new_with_quality(&mut jpeg, 66)
            .encode_image(&rgb)
            .map_err(err)?;
    }
    if jpeg.len() > MAX_ENCODED_IMAGE {
        return Err("Изображение превышает предел сжатого PDF-ресурса.".into());
    }
    Ok(EncodedImage {
        jpeg,
        width,
        height,
    })
}
fn load_logo(options: &PdfOptions) -> Rp<Option<EncodedImage>> {
    let Some(s) = options
        .logo_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let p = Path::new(s);
    if !p
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
    {
        return Err("Для логотипа выберите локальный JPG или PNG.".into());
    }
    let bytes = read_bounded(p, 8 * 1024 * 1024)?;
    encode_image(&bytes, 700, 300, true).map(Some)
}
fn encode_source(source: &ImageSource<'_>) -> Rp<EncodedImage> {
    if source.data.len() > (MAX_SOURCE_IMAGE + 2) / 3 * 4 + 8 {
        return Err("Исходное изображение слишком большое.".into());
    }
    let raw = STANDARD
        .decode(source.data)
        .map_err(|_| "Некорректное изображение.".to_string())?;
    match source.kind {
        ImageKind::Photo => encode_image(&raw, 1100, 900, false),
        ImageKind::Plan => encode_image(&raw, 1400, 1100, false),
    }
}

/// First reserve one photo and one plan per property; distribute remaining
/// capacity round-robin. The PDF never loads more than MAX_IMAGES decoded images.
fn prepare<'a>(entries: &'a [Entry], report: &mut PdfReport) -> Vec<PreparedProperty<'a>> {
    let lists: Vec<Vec<ImageSource>> = entries
        .iter()
        .map(|e| {
            let mut sources = Vec::new();
            if e.photos.is_empty() && !e.photo.is_empty() {
                sources.push(ImageSource {
                    kind: ImageKind::Photo,
                    data: &e.photo,
                });
            } else {
                for p in &e.photos {
                    let kind = match p.kind.as_str() {
                        "Фото" => ImageKind::Photo,
                        "Планировка" => ImageKind::Plan,
                        _ => {
                            report.skipped_images += 1;
                            continue;
                        }
                    };
                    if p.data.is_empty() {
                        report.skipped_images += 1;
                        continue;
                    }
                    sources.push(ImageSource {
                        kind,
                        data: &p.data,
                    });
                }
            }
            sources
        })
        .collect();
    let mut chosen: Vec<Vec<bool>> = lists.iter().map(|p| vec![false; p.len()]).collect();
    let mut count = 0usize;
    for (i, list) in lists.iter().enumerate() {
        for kind in [ImageKind::Photo, ImageKind::Plan] {
            if let Some(j) = list.iter().position(|p| p.kind == kind) {
                if count < MAX_IMAGES {
                    chosen[i][j] = true;
                    count += 1;
                }
            }
        }
    }
    let max_len = lists.iter().map(Vec::len).max().unwrap_or(0);
    for j in 0..max_len {
        if count >= MAX_IMAGES {
            break;
        }
        for i in 0..lists.len() {
            if count >= MAX_IMAGES {
                break;
            }
            if j < lists[i].len() && !chosen[i][j] {
                chosen[i][j] = true;
                count += 1;
            }
        }
    }
    let mut bytes = 0usize;
    let mut result = Vec::with_capacity(entries.len());
    for (i, entry) in entries.iter().enumerate() {
        let mut images = Vec::new();
        for (j, source) in lists[i].iter().enumerate() {
            if !chosen[i][j] {
                report.omitted_images += 1;
                continue;
            }
            if bytes >= MAX_ENCODED_TOTAL {
                report.omitted_images += 1;
                continue;
            }
            match encode_source(source) {
                Ok(image) if image.jpeg.len() <= MAX_ENCODED_TOTAL - bytes => {
                    bytes += image.jpeg.len();
                    match source.kind {
                        ImageKind::Photo => report.photos += 1,
                        ImageKind::Plan => report.plans += 1,
                    }
                    images.push(PreparedImage {
                        kind: source.kind,
                        image,
                    });
                }
                Ok(_) => report.omitted_images += 1,
                Err(_) => report.skipped_images += 1,
            }
        }
        result.push(PreparedProperty { entry, images });
    }
    result
}

struct Ids(i32);
impl Ids {
    fn next(&mut self) -> Ref {
        let id = Ref::new(self.0);
        self.0 += 1;
        id
    }
}
#[derive(Clone, Copy)]
struct FontRefs {
    type0: Ref,
    cid: Ref,
    descriptor: Ref,
    file: Ref,
    cmap: Ref,
    cid_to_gid: Ref,
}
impl FontRefs {
    fn new(ids: &mut Ids) -> Self {
        Self {
            type0: ids.next(),
            cid: ids.next(),
            descriptor: ids.next(),
            file: ids.next(),
            cmap: ids.next(),
            cid_to_gid: ids.next(),
        }
    }
}
struct Typeface {
    bytes: &'static [u8],
    face: Face<'static>,
    name: Name<'static>,
    resource: Name<'static>,
    refs: FontRefs,
    bold: bool,
    mapping: BTreeMap<char, u16>,
    // Index in entries is CID. CID 0 stays reserved for .notdef.
    entries: Vec<(char, u16, f32)>,
}
impl Typeface {
    fn new(bytes: &'static [u8], bold: bool, ids: &mut Ids) -> Rp<Self> {
        let face = Face::parse(bytes, 0).map_err(|_| "Встроенный шрифт повреждён.".to_string())?;
        let mut font = Self {
            bytes,
            face,
            name: if bold {
                Name(b"DejaVuSans-Bold")
            } else {
                Name(b"DejaVuSans")
            },
            resource: if bold { Name(b"FB") } else { Name(b"FR") },
            refs: FontRefs::new(ids),
            bold,
            mapping: BTreeMap::new(),
            entries: vec![('?', 0, 0.0)],
        };
        // Always include a predictable fallback glyph and space.
        font.cid('?');
        font.cid(' ');
        Ok(font)
    }
    fn printable(&self, ch: char) -> char {
        if self.face.glyph_index(ch).is_some() {
            ch
        } else if self.face.glyph_index('\u{fffd}').is_some() {
            '\u{fffd}'
        } else {
            '?'
        }
    }
    fn advance(&self, ch: char) -> f32 {
        let ch = self.printable(ch);
        let gid = self
            .face
            .glyph_index(ch)
            .map(|g| {
                self.face
                    .glyph_hor_advance(g)
                    .unwrap_or(self.face.units_per_em()) as f32
            })
            .unwrap_or(600.0);
        gid / self.face.units_per_em() as f32 * 1000.0
    }
    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|ch| self.advance(ch)).sum::<f32>() * size / 1000.0
    }
    fn cid(&mut self, ch: char) -> u16 {
        let ch = self.printable(ch);
        if let Some(cid) = self.mapping.get(&ch) {
            return *cid;
        }
        if self.entries.len() >= u16::MAX as usize {
            return self.mapping[&'?'];
        }
        let cid = self.entries.len() as u16;
        let gid = self.face.glyph_index(ch).map(|g| g.0).unwrap_or(0);
        let width = self.advance(ch);
        self.entries.push((ch, gid, width));
        self.mapping.insert(ch, cid);
        cid
    }
    fn encode(&mut self, text: &str) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(text.len() * 2);
        for ch in text.chars() {
            bytes.extend(self.cid(ch).to_be_bytes());
        }
        bytes
    }
    fn embed(&self, pdf: &mut Pdf) {
        let r = self.refs;
        let scale = 1000.0 / self.face.units_per_em() as f32;
        let bbox = self.face.global_bounding_box();
        let info = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        pdf.type0_font(r.type0)
            .base_font(self.name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(r.cid)
            .to_unicode(r.cmap);
        {
            let mut font = pdf.cid_font(r.cid);
            font.subtype(CidFontType::Type2)
                .base_font(self.name)
                .system_info(info)
                .font_descriptor(r.descriptor)
                .default_width(1000.0)
                .cid_to_gid_map_stream(r.cid_to_gid);
            font.widths()
                .consecutive(0, self.entries.iter().map(|x| x.2));
        }
        pdf.font_descriptor(r.descriptor)
            .name(self.name)
            .family(Str(b"DejaVu Sans"))
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(
                bbox.x_min as f32 * scale,
                bbox.y_min as f32 * scale,
                bbox.x_max as f32 * scale,
                bbox.y_max as f32 * scale,
            ))
            .italic_angle(0.0)
            .ascent(self.face.ascender() as f32 * scale)
            .descent(self.face.descender() as f32 * scale)
            .cap_height(self.face.capital_height().unwrap_or(self.face.ascender()) as f32 * scale)
            .stem_v(if self.bold { 120.0 } else { 80.0 })
            .weight(if self.bold { 700 } else { 400 })
            .font_file2(r.file);
        {
            let mut stream = pdf.stream(r.file, self.bytes);
            stream.pair(Name(b"Length1"), self.bytes.len() as i32);
        }
        let mut gids = Vec::with_capacity(self.entries.len() * 2);
        let mut cmap = UnicodeCmap::<u16>::new(Name(b"RealtyPocketUnicode"), info);
        for (i, &(ch, gid, _)) in self.entries.iter().enumerate() {
            gids.extend(gid.to_be_bytes());
            if i > 0 {
                cmap.pair(i as u16, ch);
            }
        }
        pdf.stream(r.cid_to_gid, &gids);
        pdf.stream(r.cmap, &cmap.finish());
    }
}

struct Fonts {
    regular: Typeface,
    bold: Typeface,
}
impl Fonts {
    fn new(ids: &mut Ids) -> Rp<Self> {
        Ok(Self {
            regular: Typeface::new(REGULAR, false, ids)?,
            bold: Typeface::new(BOLD, true, ids)?,
        })
    }
}

fn clean_text(raw: &str, limit: usize) -> (String, bool) {
    // Remove controls and directional overrides; do not allow invisible text
    // controls to change the reading order of links or other source data.
    let normalized: String = raw
        .chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some(' ')
            } else if c.is_control()
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')
            {
                None
            } else {
                Some(c)
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let truncated = normalized.chars().count() > limit;
    (normalized.chars().take(limit).collect(), truncated)
}
fn text_lines(
    font: &Typeface,
    raw: &str,
    size: f32,
    width: f32,
    max_lines: usize,
    limit: usize,
) -> (Vec<String>, bool) {
    let (text, mut clipped) = clean_text(raw, limit);
    let text: String = text.chars().map(|ch| font.printable(ch)).collect();
    let mut all = Vec::<String>::new();
    let mut line = String::new();
    let mut used = 0.0f32;
    let space = font.width(" ", size);
    for word in text.split_whitespace() {
        let word_width = font.width(word, size);
        if !line.is_empty() {
            if used + space + word_width <= width {
                line.push(' ');
                used += space;
            } else {
                all.push(std::mem::take(&mut line));
                used = 0.0;
            }
        }
        for ch in word.chars() {
            let w = font.advance(ch) * size / 1000.0;
            if used + w > width && !line.is_empty() {
                all.push(std::mem::take(&mut line));
                used = 0.0;
            }
            line.push(ch);
            used += w;
        }
    }
    if !line.is_empty() {
        all.push(line);
    }
    if all.len() > max_lines {
        all.truncate(max_lines);
        clipped = true;
    }
    if clipped {
        let ellipsis = font.printable('…');
        if let Some(last) = all.last_mut() {
            while !last.is_empty()
                && font.width(last, size) + font.advance(ellipsis) * size / 1000.0 > width
            {
                last.pop();
            }
            last.push(ellipsis);
        } else {
            all.push(ellipsis.to_string());
        }
    }
    (all, clipped)
}
fn value(v: &str) -> &str {
    if v.trim().is_empty() {
        "Не указано"
    } else {
        v
    }
}
fn decimal(n: f64, precision: usize) -> String {
    if !n.is_finite() {
        return "Не указано".into();
    }
    let s = format!("{n:.precision$}");
    let (whole, decimal) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    let len = whole.chars().count();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    let fractional = decimal.trim_end_matches('0');
    if !fractional.is_empty() {
        out.push(',');
        out.push_str(fractional);
    }
    out
}
fn money(n: f64) -> String {
    format!("{} ₽", decimal(n, 2))
}
fn price_text(e: &Entry) -> String {
    number(&e.price, true)
        .map(money)
        .unwrap_or_else(|| value(&e.price).to_owned())
}
fn area_text(e: &Entry) -> String {
    area_number(&e.area)
        .map(|n| format!("{} м²", decimal(n, 2)))
        .unwrap_or_else(|| value(&e.area).to_owned())
}
fn price_m2(e: &Entry) -> String {
    match (number(&e.price, true), area_number(&e.area)) {
        (Some(p), Some(a)) if (p / a).is_finite() => {
            format!("{} ₽/м²", decimal((p / a).round(), 0))
        }
        _ => "Не рассчитано".into(),
    }
}

#[derive(Clone, Copy)]
struct PdfImage {
    id: Ref,
    width: u32,
    height: u32,
}
fn embed_image(pdf: &mut Pdf, ids: &mut Ids, img: EncodedImage) -> PdfImage {
    let id = ids.next();
    {
        let mut x = pdf.image_xobject(id, &img.jpeg);
        x.filter(Filter::DctDecode);
        x.width(img.width as i32)
            .height(img.height as i32)
            .bits_per_component(8);
        x.color_space().device_rgb();
    }
    PdfImage {
        id,
        width: img.width,
        height: img.height,
    }
}
struct Link {
    url: String,
    rect: Rect,
}
struct Canvas {
    content: Content,
    images: Vec<(String, Ref)>,
    link: Option<Link>,
    palette: Palette,
}
impl Canvas {
    fn new(palette: Palette) -> Self {
        let mut page = Self {
            content: Content::new(),
            images: Vec::new(),
            link: None,
            palette,
        };
        page.fill(0.0, 0.0, W, H, palette.bg);
        page
    }
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.content
            .set_fill_rgb(c.0, c.1, c.2)
            .rect(x, y, w, h)
            .fill_nonzero();
    }
    fn stroke(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.content
            .set_line_width(0.8)
            .set_stroke_rgb(c.0, c.1, c.2)
            .rect(x, y, w, h)
            .stroke();
    }
    fn text(&mut self, font: &mut Typeface, s: &str, x: f32, y: f32, size: f32, c: Color) {
        if s.is_empty() {
            return;
        }
        let bytes = font.encode(s);
        self.content
            .begin_text()
            .set_fill_rgb(c.0, c.1, c.2)
            .set_font(font.resource, size)
            .set_text_matrix([1.0, 0.0, 0.0, 1.0, x, y])
            .show(Str(&bytes))
            .end_text();
    }
    #[allow(clippy::too_many_arguments)]
    fn block(
        &mut self,
        font: &mut Typeface,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        width: f32,
        lines: usize,
        leading: f32,
        c: Color,
        limit: usize,
        report: &mut PdfReport,
    ) {
        let (lines_out, clipped) = text_lines(font, text, size, width, lines, limit);
        if clipped {
            report.truncated_texts += 1;
        }
        for (i, s) in lines_out.iter().enumerate() {
            self.text(font, s, x, y - i as f32 * leading, size, c);
        }
    }
    fn image(&mut self, img: PdfImage, x: f32, y: f32, w: f32, h: f32) {
        let factor = (w / img.width as f32).min(h / img.height as f32);
        let iw = img.width as f32 * factor;
        let ih = img.height as f32 * factor;
        let name = format!("Im{}", self.images.len() + 1);
        self.content
            .save_state()
            .transform([iw, 0.0, 0.0, ih, x + (w - iw) / 2.0, y + (h - ih) / 2.0])
            .x_object(Name(name.as_bytes()))
            .restore_state();
        self.images.push((name, img.id));
    }
    fn header(&mut self, fonts: &mut Fonts, label: &str, logo: Option<PdfImage>) {
        let p = self.palette;
        self.fill(M, H - 49.0, 5.0, 20.0, p.accent);
        self.text(&mut fonts.bold, label, M + 13.0, H - 44.0, 10.0, p.accent);
        if let Some(logo) = logo {
            self.fill(W - M - 106.0, H - 62.0, 106.0, 39.0, p.image_bg);
            self.image(logo, W - M - 100.0, H - 58.0, 94.0, 31.0);
        } else {
            self.text(
                &mut fonts.bold,
                "RealtyPocket",
                W - M - 91.0,
                H - 44.0,
                11.0,
                p.muted,
            );
        }
    }
    fn footer(&mut self, fonts: &mut Fonts, page: usize, total: usize) {
        let p = self.palette;
        self.fill(M, 42.0, CW, 0.8, p.line);
        self.text(
            &mut fonts.regular,
            "Цены и сведения требуют проверки перед сделкой.",
            M,
            25.0,
            9.0,
            p.muted,
        );
        let txt = format!("{page:02} / {total:02}");
        let width = fonts.bold.width(&txt, 9.0);
        self.text(&mut fonts.bold, &txt, W - M - width, 25.0, 9.0, p.muted);
    }
    fn metric(
        &mut self,
        fonts: &mut Fonts,
        label: &str,
        val: &str,
        x: f32,
        y: f32,
        w: f32,
        report: &mut PdfReport,
    ) {
        let p = self.palette;
        self.text(&mut fonts.regular, label, x, y + 18.0, 10.0, p.muted);
        // Keep long localized values readable without spilling across columns.
        let mut size = 19.0;
        while size > 12.0 && fonts.bold.width(val, size) > w {
            size -= 1.0;
        }
        self.block(
            &mut fonts.bold,
            val,
            x,
            y,
            size,
            w,
            1,
            size + 3.0,
            p.ink,
            120,
            report,
        );
    }
    fn tile(
        &mut self,
        fonts: &mut Fonts,
        kind: ImageKind,
        img: Option<PdfImage>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let p = self.palette;
        self.fill(x, y, w, h, p.paper);
        self.stroke(x, y, w, h, p.line);
        self.text(
            &mut fonts.bold,
            kind.label(),
            x + 11.0,
            y + h - 18.0,
            10.0,
            p.ink,
        );
        if let Some(img) = img {
            self.fill(x + 8.0, y + 8.0, w - 16.0, h - 34.0, p.image_bg);
            self.image(img, x + 9.0, y + 9.0, w - 18.0, h - 36.0);
        } else {
            let label = "Нет изображения";
            let width = fonts.regular.width(label, 12.0);
            self.stroke(x + 12.0, y + 12.0, w - 24.0, h - 46.0, p.line);
            self.text(
                &mut fonts.regular,
                label,
                x + (w - width) / 2.0,
                y + (h - 30.0) / 2.0,
                12.0,
                p.muted,
            );
        }
    }
    fn finish(self, pdf: &mut Pdf, ids: &mut Ids, tree: Ref, fonts: &Fonts, pages: &mut Vec<Ref>) {
        let page_id = ids.next();
        let content_id = ids.next();
        let annotation_id = self.link.as_ref().map(|_| ids.next());
        let mut page = pdf.page(page_id);
        page.parent(tree)
            .media_box(Rect::new(0.0, 0.0, W, H))
            .contents(content_id);
        if let Some(id) = annotation_id {
            page.annotations([id]);
        }
        {
            let mut resources = page.resources();
            resources
                .fonts()
                .pair(fonts.regular.resource, fonts.regular.refs.type0)
                .pair(fonts.bold.resource, fonts.bold.refs.type0);
            if !self.images.is_empty() {
                let mut objects = resources.x_objects();
                for (name, id) in &self.images {
                    objects.pair(Name(name.as_bytes()), *id);
                }
            }
        }
        page.finish();
        if let (Some(link), Some(id)) = (self.link, annotation_id) {
            let mut ann = pdf.annotation(id);
            ann.subtype(AnnotationType::Link)
                .rect(link.rect)
                .contents(TextStr("Открыть объявление"));
            ann.border(0.0, 0.0, 0.0, None);
            ann.action()
                .action_type(ActionType::Uri)
                .uri(Str(link.url.as_bytes()));
        }
        pdf.stream(content_id, &self.content.finish());
        pages.push(page_id);
    }
}

fn cover(
    fonts: &mut Fonts,
    p: Palette,
    options: &PdfOptions,
    logo: Option<PdfImage>,
    report: &mut PdfReport,
) -> Canvas {
    let mut c = Canvas::new(p);
    c.header(fonts, "ПОДБОРКА · НЕДВИЖИМОСТЬ", logo);
    c.fill(M, 650.0, 7.0, 105.0, p.accent);
    let title = if options.title.trim().is_empty() {
        "Подборка недвижимости"
    } else {
        &options.title
    };
    c.block(
        &mut fonts.bold,
        title,
        M + 25.0,
        727.0,
        34.0,
        CW - 25.0,
        4,
        43.0,
        p.ink,
        260,
        report,
    );
    if !options.subtitle.trim().is_empty() {
        c.block(
            &mut fonts.regular,
            &options.subtitle,
            M + 25.0,
            535.0,
            14.0,
            CW - 25.0,
            4,
            22.0,
            p.muted,
            450,
            report,
        );
    } else {
        c.text(
            &mut fonts.regular,
            "Сохранённые варианты для сравнения и выбора.",
            M + 25.0,
            535.0,
            13.0,
            p.muted,
        );
    }
    c.fill(M, 230.0, CW, 170.0, p.paper);
    c.stroke(M, 230.0, CW, 170.0, p.line);
    c.text(&mut fonts.bold, "В подборке", M + 20.0, 369.0, 14.0, p.ink);
    let pieces = [
        ("Объектов", report.properties),
        ("Фотографий", report.photos),
        ("Планировок", report.plans),
    ];
    let col = (CW - 40.0) / 3.0;
    for (i, (label, count)) in pieces.iter().enumerate() {
        let x = M + 20.0 + col * i as f32;
        if i > 0 {
            c.fill(x - 12.0, 260.0, 0.8, 87.0, p.line);
        }
        c.text(
            &mut fonts.bold,
            &count.to_string(),
            x,
            305.0,
            30.0,
            p.accent,
        );
        c.text(&mut fonts.regular, label, x, 277.0, 11.0, p.muted);
    }
    c.fill(M, 114.0, CW, 55.0, p.accent);
    c.text(
        &mut fonts.bold,
        "Характеристики, цены, фотографии и планы",
        M + 15.0,
        145.0,
        12.0,
        p.on_accent,
    );
    c.text(
        &mut fonts.regular,
        "Исходные ссылки указаны в карточках объектов.",
        M + 15.0,
        128.0,
        10.0,
        p.on_accent,
    );
    c.footer(fonts, 1, report.pages);
    c
}

fn property_page(
    fonts: &mut Fonts,
    p: Palette,
    e: &Entry,
    idx: usize,
    total_props: usize,
    photo: Option<PdfImage>,
    plan: Option<PdfImage>,
    logo: Option<PdfImage>,
    include_notes: bool,
    page: usize,
    report: &mut PdfReport,
) -> Canvas {
    let mut c = Canvas::new(p);
    c.header(
        fonts,
        &format!("ОБЪЕКТ {:02} / {:02}", idx, total_props),
        logo,
    );
    c.block(
        &mut fonts.bold,
        value(&e.title),
        M,
        758.0,
        22.0,
        CW,
        2,
        27.0,
        p.ink,
        240,
        report,
    );
    let col = (CW - 18.0) / 2.0;
    c.text(&mut fonts.bold, "ЖИЛОЙ КОМПЛЕКС", M, 696.0, 9.0, p.muted);
    c.text(
        &mut fonts.bold,
        "АДРЕС",
        M + col + 18.0,
        696.0,
        9.0,
        p.muted,
    );
    c.block(
        &mut fonts.regular,
        value(&e.complex),
        M,
        678.0,
        12.0,
        col,
        2,
        15.0,
        p.ink,
        160,
        report,
    );
    c.block(
        &mut fonts.regular,
        value(&e.address),
        M + col + 18.0,
        678.0,
        12.0,
        col,
        2,
        15.0,
        p.ink,
        220,
        report,
    );
    c.fill(M, 540.0, CW, 106.0, p.paper);
    c.stroke(M, 540.0, CW, 106.0, p.line);
    c.fill(M + 13.0 + col, 550.0, 0.8, 86.0, p.line);
    let mx = M + 13.0;
    let mx2 = M + 28.0 + col;
    let mw = col - 22.0;
    c.metric(fonts, "Цена объекта", &price_text(e), mx, 610.0, mw, report);
    c.metric(fonts, "Цена за м²", &price_m2(e), mx2, 610.0, mw, report);
    c.metric(fonts, "Площадь", &area_text(e), mx, 555.0, mw, report);
    c.metric(fonts, "Комнаты", value(&e.rooms), mx2, 555.0, mw, report);
    c.tile(fonts, ImageKind::Photo, photo, M, 300.0, col, 225.0);
    c.tile(
        fonts,
        ImageKind::Plan,
        plan,
        M + col + 18.0,
        300.0,
        col,
        225.0,
    );
    c.text(
        &mut fonts.bold,
        "ИСХОДНОЕ ОБЪЯВЛЕНИЕ",
        M,
        275.0,
        10.0,
        p.muted,
    );
    if let Ok(url) = checked_url(&e.link) {
        let link = url.to_string();
        c.block(
            &mut fonts.regular,
            &link,
            M,
            256.0,
            10.0,
            CW,
            2,
            14.0,
            p.accent,
            1024,
            report,
        );
        c.link = Some(Link {
            url: link,
            rect: Rect::new(M, 231.0, W - M, 267.0),
        });
    } else {
        c.text(
            &mut fonts.regular,
            "Ссылка не указана или недействительна.",
            M,
            256.0,
            10.0,
            p.muted,
        );
    }
    // Notes are private and deliberately omitted from PDF unless explicitly enabled.
    if include_notes && !e.notes.trim().is_empty() {
        c.text(&mut fonts.bold, "ЗАМЕТКИ", M, 214.0, 10.0, p.muted);
        c.block(
            &mut fonts.regular,
            &e.notes,
            M,
            194.0,
            11.0,
            CW,
            7,
            17.0,
            p.ink,
            1000,
            report,
        );
    }
    c.footer(fonts, page, report.pages);
    c
}

fn gallery_page(
    fonts: &mut Fonts,
    p: Palette,
    e: &Entry,
    idx: usize,
    total_props: usize,
    images: &[(ImageKind, PdfImage)],
    logo: Option<PdfImage>,
    page: usize,
    report: &mut PdfReport,
) -> Canvas {
    let mut c = Canvas::new(p);
    c.header(
        fonts,
        &format!("ГАЛЕРЕЯ · ОБЪЕКТ {:02} / {:02}", idx, total_props),
        logo,
    );
    c.block(
        &mut fonts.bold,
        value(&e.title),
        M,
        754.0,
        21.0,
        CW,
        2,
        26.0,
        p.ink,
        240,
        report,
    );
    let gap = 18.0;
    let col = (CW - gap) / 2.0;
    for (i, (kind, img)) in images.iter().enumerate() {
        let x = M + (i % 2) as f32 * (col + gap);
        let y = 430.0 - (i / 2) as f32 * 288.0;
        c.tile(fonts, *kind, Some(*img), x, y, col, 258.0);
    }
    c.footer(fonts, page, report.pages);
    c
}

/// Write a complete immutable presentation into a newly created temporary file,
/// then persist atomically at the user-selected PDF path. Existing database or
/// backup paths cannot be selected accidentally due to the PDF extension gate.
pub fn write(path: &Path, entries: &[Entry], options: &PdfOptions) -> Rp<PdfReport> {
    if entries.is_empty() {
        return Err("Выберите хотя бы один объект.".into());
    }
    if entries.len() > MAX_PROPERTIES {
        return Err(format!(
            "В одной PDF-подборке не более {MAX_PROPERTIES} объектов. Разделите список."
        ));
    }
    if !local_path(path)
        || !path
            .extension()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.eq_ignore_ascii_case("pdf"))
    {
        return Err("Выберите локальный файл с расширением PDF.".into());
    }
    let p = palette(&options.design)?;
    let logo = load_logo(options)?;
    let mut report = PdfReport {
        properties: entries.len(),
        ..PdfReport::default()
    };
    let prepared = prepare(entries, &mut report);
    report.pages = 1 + prepared
        .iter()
        .map(PreparedProperty::page_count)
        .sum::<usize>();
    if report.pages > MAX_PAGES {
        return Err("Слишком много страниц. Разделите подборку.".into());
    }
    let mut ids = Ids(1);
    let catalog = ids.next();
    let tree = ids.next();
    let info = ids.next();
    let mut fonts = Fonts::new(&mut ids)?;
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(tree);
    let (title, _) = clean_text(
        if options.title.trim().is_empty() {
            "Подборка недвижимости"
        } else {
            &options.title
        },
        260,
    );
    pdf.document_info(info)
        .title(TextStr(&title))
        .producer(TextStr("RealtyPocket PDF"));
    let logo = logo.map(|img| embed_image(&mut pdf, &mut ids, img));
    let mut pages = Vec::new();
    cover(&mut fonts, p, options, logo, &mut report)
        .finish(&mut pdf, &mut ids, tree, &fonts, &mut pages);
    for (index, prop) in prepared.into_iter().enumerate() {
        let mut first_photo = None;
        let mut first_plan = None;
        let mut extras = Vec::new();
        for i in prop.images {
            let img = embed_image(&mut pdf, &mut ids, i.image);
            match i.kind {
                ImageKind::Photo if first_photo.is_none() => first_photo = Some(img),
                ImageKind::Plan if first_plan.is_none() => first_plan = Some(img),
                _ => extras.push((i.kind, img)),
            }
        }
        let page = pages.len() + 1;
        property_page(
            &mut fonts,
            p,
            prop.entry,
            index + 1,
            entries.len(),
            first_photo,
            first_plan,
            logo,
            options.include_notes,
            page,
            &mut report,
        )
        .finish(&mut pdf, &mut ids, tree, &fonts, &mut pages);
        for gallery in extras.chunks(4) {
            let page = pages.len() + 1;
            gallery_page(
                &mut fonts,
                p,
                prop.entry,
                index + 1,
                entries.len(),
                gallery,
                logo,
                page,
                &mut report,
            )
            .finish(&mut pdf, &mut ids, tree, &fonts, &mut pages);
        }
    }
    fonts.regular.embed(&mut pdf);
    fonts.bold.embed(&mut pdf);
    let actual = pages.len();
    if actual != report.pages {
        return Err("Ошибка подсчёта страниц PDF.".into());
    }
    pdf.pages(tree).kids(pages).count(actual as i32);
    let bytes = pdf.finish();
    if bytes.len() > MAX_PDF_BYTES {
        return Err("PDF слишком большой. Разделите подборку.".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or("Неверная папка PDF.")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
    temp.write_all(&bytes).map_err(err)?;
    temp.as_file().sync_all().map_err(err)?;
    temp.persist(path).map_err(err)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Photo;
    use std::fs;

    fn image_data() -> String {
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(48, 32)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        STANDARD.encode(buf.into_inner())
    }
    fn sample() -> Entry {
        Entry {
            title: "Квартира с видом на город".into(),
            complex: "ЖК Береговой".into(),
            address: "Москва, улица Примерная, дом 1".into(),
            price: "12 500 000 ₽".into(),
            area: "50,0".into(),
            rooms: "2".into(),
            link: "https://example.invalid/listing".into(),
            notes: "ВНУТРЕННЯЯ ЗАМЕТКА, НЕ ОТПРАВЛЯТЬ".into(),
            photos: vec![
                Photo {
                    kind: "Фото".into(),
                    data: image_data(),
                },
                Photo {
                    kind: "Планировка".into(),
                    data: image_data(),
                },
                Photo {
                    kind: "Фото".into(),
                    data: image_data(),
                },
                Photo {
                    kind: "Фото".into(),
                    data: "broken".into(),
                },
            ],
            ..Entry::default()
        }
    }
    #[test]
    fn actual_pdf_unicode_images_and_pages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("presentation.pdf");
        let entries = [
            sample(),
            Entry {
                title: "Новый объект без фотографий".into(),
                ..Entry::default()
            },
        ];
        let report = write(&path, &entries, &PdfOptions::default()).unwrap();
        assert_eq!(
            (
                report.properties,
                report.pages,
                report.photos,
                report.plans,
                report.skipped_images,
                report.omitted_images
            ),
            (2, 4, 2, 1, 1, 0)
        );
        let b = fs::read(path).unwrap();
        assert!(b.starts_with(b"%PDF-"));
        let end = b.iter().rposition(|c| !c.is_ascii_whitespace()).unwrap() + 1;
        assert!(b[..end].ends_with(b"%%EOF"));
        for needle in [
            b"/ToUnicode".as_slice(),
            b"/CIDToGIDMap",
            b"/FontFile2",
            b"/Image",
            b"https://example.invalid/listing",
        ] {
            assert!(b.windows(needle.len()).any(|x| x == needle));
        }
    }
    #[test]
    fn pdf_limits_and_designs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pdf");
        assert!(write(&path, &[], &PdfOptions::default()).is_err());
        assert!(
            write(
                &path,
                &vec![sample(); MAX_PROPERTIES + 1],
                &PdfOptions::default()
            )
            .is_err()
        );
        assert!(
            write(
                &dir.path().join("bad.sqlite3"),
                &[sample()],
                &PdfOptions::default()
            )
            .is_err()
        );
        assert!(
            write(
                &path,
                &[sample()],
                &PdfOptions {
                    design: "invalid".into(),
                    ..Default::default()
                }
            )
            .is_err()
        );
        for design in ["premium", "dark"] {
            let report = write(
                &path,
                &[sample()],
                &PdfOptions {
                    design: design.into(),
                    include_notes: true,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(report.pages, 3);
        }
        let mut ids = Ids(1);
        let fonts = Fonts::new(&mut ids).unwrap();
        let (lines, truncated) = text_lines(
            &fonts.bold,
            &"Длинное название с описанием ".repeat(100),
            22.0,
            180.0,
            2,
            400,
        );
        assert!(truncated && lines.len() == 2);
        assert!(lines.iter().all(|l| fonts.bold.width(l, 22.0) <= 180.0));
    }
    #[test]
    fn bounded_image_selection_omits_intentionally() {
        let images = vec![
            Photo {
                kind: "Фото".into(),
                data: image_data()
            };
            5
        ];
        let entries = vec![
            Entry {
                title: "Тест".into(),
                photos: images,
                ..Entry::default()
            };
            MAX_PROPERTIES
        ];
        let mut report = PdfReport::default();
        let selected = prepare(&entries, &mut report);
        assert_eq!(selected.len(), MAX_PROPERTIES);
        assert_eq!(report.photos, MAX_IMAGES);
        assert_eq!(report.omitted_images, 25);
        assert_eq!(report.skipped_images, 0);
    }
}
