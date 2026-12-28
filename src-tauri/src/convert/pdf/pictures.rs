//! The pictures inside the text of a PDF (figures, illustrations, photos), each put back among
//! the paragraphs where it stands on its page.
//!
//! The content of each page is walked again, with every form it draws, following the
//! transformation in force: that gives each picture drawn and the box it takes on the page. Not
//! every picture drawn is one to keep:
//! - a small one is a rule, an ornament, a bullet: under 48 pixels a side, under half an inch on
//!   the page, or under 2 % of the page;
//! - one with text over it is a background: the scan of a page under its recognised text, a tint
//!   behind a box. A book where more than half of the pages carry a picture covering most of the
//!   page is a scan with a text layer: none of those pictures is kept, text over it or not;
//! - the picture covering most of the first page is the cover;
//! - a picture drawn on three pages or more is a decoration (a logo, a frame, a paper texture)
//!   and is never kept; one drawn on two pages is kept the first time only;
//! - masks (stencils, soft masks) have no picture of their own, and what an optional layer turned
//!   off hides is not drawn.
//!
//! A picture is kept as its own bytes when e-readers show them: a JPEG as it is (a CMYK one, which
//! many readers show inverted, made RGB). JPEG 2000 is shown by no e-reader and is left out. The
//! others (Flate, LZW, fax, JBIG2…) are made into a PNG, with the transparency of their soft mask,
//! or into a JPEG when that is smaller and nothing is transparent (a photograph). Nothing is
//! decoded beyond the limits of `bounds.rs`, and the pictures of a book together take no more
//! than `budget`: one that would go past it is left out. A picture that cannot be read is left
//! out, and only it.

use super::layout::{self, Block, Flow, Kind};
use crate::convert::book::{Book, escape};
use crate::convert::bounds::{PICTURE_BYTES, PICTURE_SIDE};
use pdfboss_core::content::{ContentOps, ImageParams, Op};
use pdfboss_core::{Dict, Document, Immediate, Matrix, Name, ObjRef, Object, OcState, Rect, Stream, block_on};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::sync::Arc;

/// Fewer pixels than this on a side: an ornament, a bullet, a rule.
const LEAST_PIXELS: u32 = 48;
/// Less than this on the page on its shorter side (half an inch): a rule, an ornament.
const LEAST_SIDE: f32 = 36.0;
/// Less than this share of the page: an ornament, a dropped capital.
const LEAST_SHARE: f32 = 0.02;
/// A picture covering this share of the page or more covers the page.
const FULL_SHARE: f32 = 0.6;
/// The most one picture may take in the book.
const ONE_PICTURE: usize = 32 << 20;
/// The most the pictures of a book may take together, whatever the size of the PDF.
const ALL_PICTURES: usize = 128 << 20;
/// Boxes on a page that near (in points) are one at the other's edge.
const NEAR: f32 = 2.0;
/// Forms drawn inside forms, and forms drawn on one page, past which the rest is not walked.
const FORM_DEPTH: usize = 12;
const FORMS: usize = 1_000;
/// What a page's content comes to, each form counted as often as it is drawn, past which the rest
/// is not walked: a limit against a page made to harm.
const CONTENT: usize = 64 << 20;

/// How much the pictures of a book made from a PDF of `pdf_len` bytes may take together: twice
/// the PDF, and 16 MB more (a PNG made from a picture can be bigger than it was in the PDF), up to
/// `ALL_PICTURES`.
pub fn budget(pdf_len: usize) -> usize {
    (16usize << 20).saturating_add(pdf_len.saturating_mul(2)).min(ALL_PICTURES)
}

/// A picture to put in the text.
pub struct Picture {
    /// The page it is drawn on (0-based).
    pub page: usize,
    /// Its top, down from the top of the page.
    pub top: f32,
    /// Its width as a share of the page's.
    pub width: f32,
    pub media_type: &'static str,
    pub data: Vec<u8>,
}

/// A picture drawn on a page, not read yet.
pub(super) struct Drawn {
    page: usize,
    /// Its box on the page, cut to the page's crop box, from the page's top left corner.
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    /// The share of the page it covers.
    pub(super) share: f32,
    /// Its width as a share of the page's.
    width_share: f32,
    /// Its size in pixels, as its dictionary says.
    width: u32,
    height: u32,
    /// `/ImageMask`: a stencil painted in the colour in force, no picture of its own.
    pub(super) stencil: bool,
    /// What is under it may show through: it has a mask, or is drawn under a transparency, a
    /// blending or a mask of the page's. Whether anything does is not looked at.
    pub(super) see_through: bool,
    /// The same bytes have the same key, whichever object holds them.
    key: u64,
    /// The transformation it is drawn with: which way up it stands on the page.
    pub(super) ctm: Matrix,
    /// Its place in the order of what the page draws (pictures, paths filled or stroked, text).
    pub(super) order: usize,
    source: Source,
}

impl Drawn {
    /// The share of the picture that is on the page (the rest is past its edges).
    pub(super) fn shown(&self) -> f32 {
        let whole = Rect::new(0.0, 0.0, 1.0, 1.0).transform(self.ctm);
        let area = whole.width() * whole.height();
        if area > 0.0 { (self.right - self.left) * (self.bottom - self.top) / area } else { 0.0 }
    }

    /// Whether it hides, drawn after it, a text whose box is `text` on a page cut to `crop`.
    pub(super) fn hides(&self, text: Rect, crop: Rect) -> bool {
        text.x0.max(crop.x0) - crop.x0 >= self.left - NEAR
            && text.x1.min(crop.x1) - crop.x0 <= self.right + NEAR
            && crop.y1 - text.y1.min(crop.y1) >= self.top - NEAR
            && crop.y1 - text.y0.max(crop.y0) <= self.bottom + NEAR
    }

    /// Whether it stands straight on the page, turned by quarters only.
    pub(super) fn straight(&self) -> bool {
        let m = self.ctm;
        let flat = |x: f32, y: f32| x.abs().min(y.abs()) <= 0.01 * x.abs().max(y.abs());
        flat(m.a, m.b) && flat(m.c, m.d)
    }

    /// Whether `other` lies within it, to a point or two.
    pub(super) fn covers(&self, other: &Drawn) -> bool {
        other.left >= self.left - NEAR && other.top >= self.top - NEAR && other.right <= self.right + NEAR && other.bottom <= self.bottom + NEAR
    }

    /// How fine it is, in pixels a point of the page.
    pub(super) fn density(&self) -> f32 {
        let m = self.ctm;
        (self.width as f32 / m.a.hypot(m.b)).max(self.height as f32 / m.c.hypot(m.d))
    }
}

enum Source {
    Object(ObjRef),
    /// An inline picture, or one written into the resources rather than referred to.
    Own(Stream),
}

/// The pictures to put in the text of the book, in the order of the pages. `pages` are the texts
/// of the pages, to tell a background (with text over it) from a figure.
pub fn find(doc: &Document, pages: &[layout::Page], pdf_len: usize) -> Vec<Picture> {
    let drawn: Vec<Drawn> = pdfboss_core::map_pages(doc, |doc, page| Ok(drawn_on(doc, page))).into_iter().flat_map(|p| p.unwrap_or_default()).collect();
    if drawn.is_empty() {
        return Vec::new();
    }
    // a scan with a text layer: a picture covering most of the page on most pages
    let covered: HashSet<usize> = drawn.iter().filter(|d| !d.stencil && d.share >= FULL_SHARE).map(|d| d.page).collect();
    let scan = covered.len() * 2 > pages.len().max(1);
    let mut pages_of: HashMap<u64, HashSet<usize>> = HashMap::new();
    for d in &drawn {
        pages_of.entry(d.key).or_default().insert(d.page);
    }
    let mut left = budget(pdf_len);
    let mut kept: HashSet<u64> = HashSet::new();
    let mut found = Vec::new();
    for d in &drawn {
        let small = d.width < LEAST_PIXELS || d.height < LEAST_PIXELS || (d.right - d.left).min(d.bottom - d.top) < LEAST_SIDE || d.share < LEAST_SHARE;
        let cover = d.page == 0 && d.share >= 0.5;
        let over = pages.get(d.page).map_or(0, |p| letters_over(p, d));
        let background = over >= 150 || (d.share >= FULL_SHARE && (over >= 20 || scan));
        let decoration = pages_of.get(&d.key).is_some_and(|p| p.len() >= 3);
        if d.stencil || small || cover || background || decoration || kept.contains(&d.key) {
            continue;
        }
        let Some((media_type, data)) = read(doc, d) else { continue };
        if data.len() > ONE_PICTURE || data.len() > left {
            continue;
        }
        left -= data.len();
        kept.insert(d.key);
        found.push(Picture { page: d.page, top: d.top, width: d.width_share, media_type, data });
    }
    found
}

/// The letters of the text drawn over a picture.
fn letters_over(page: &layout::Page, d: &Drawn) -> usize {
    page.runs
        .iter()
        .filter(|r| {
            // the middle of the run, a little above its baseline
            let (x, y) = ((r.x + r.end_x) / 2.0, r.y - 0.3 * r.size);
            x >= d.left && x <= d.right && y >= d.top && y <= d.bottom
        })
        .map(|r| r.text.chars().filter(|c| c.is_alphanumeric()).count())
        .sum()
}

/// Adds the pictures to the book and puts each in the text: before the first paragraph or heading
/// that starts below its top on its page, or on a later page.
pub fn place(book: &mut Book, flow: &mut Flow, mut pictures: Vec<Picture>) {
    pictures.sort_by(|a, b| a.page.cmp(&b.page).then(a.top.total_cmp(&b.top)));
    for (k, p) in pictures.into_iter().enumerate() {
        let extension = if p.media_type == "image/png" { "png" } else { "jpg" };
        let href = book.add(&format!("images/picture{:04}.{extension}", k + 1), p.media_type, p.data);
        let width = (p.width * 100.0).round().clamp(10.0, 100.0);
        let html = format!("<img src=\"../{}\" alt=\"\" style=\"width: {width}%\"/>", escape(&href));
        let at = flow.blocks.iter().position(|b| b.page > p.page || (b.page == p.page && b.y > p.top)).unwrap_or(flow.blocks.len());
        flow.blocks.insert(at, Block { kind: Kind::Picture, html, text: String::new(), page: p.page, y: p.top, spaced: false });
    }
}

// ------------------------------------------------------------------ the pictures drawn

/// The pictures a page draws, in drawing order.
fn drawn_on(doc: &Document, page: &pdfboss_core::Page) -> Vec<Drawn> {
    walk_page(doc, page).drawn
}

/// What a page draws.
#[derive(Default)]
pub(super) struct Walked {
    /// Its pictures, in drawing order.
    pub(super) drawn: Vec<Drawn>,
    /// The place in that order of the last path it fills or strokes (or shading it paints).
    pub(super) last_paint: Option<usize>,
    /// The same of the last text it shows, invisible or not.
    pub(super) last_text: Option<usize>,
    /// Something of it could not be read, or it goes past what is walked: there may be more on the
    /// page than is said here.
    pub(super) partial: bool,
    /// It goes past what is walked (`FORM_DEPTH`, `FORMS`, `CONTENT`).
    beyond: bool,
}

/// What a page draws: its pictures, and the place among them of its last path and of its last text.
pub(super) fn walk_page(doc: &Document, page: &pdfboss_core::Page) -> Walked {
    let Ok(content) = page.content(doc) else { return Walked { partial: true, ..Walked::default() } };
    let crop = page.crop_box.normalize();
    if crop.width() <= 0.0 || crop.height() <= 0.0 {
        return Walked { partial: true, ..Walked::default() };
    }
    let mut walk = Walk { doc, oc: doc.oc_state(), page: page.index, crop, forms: 0, content: 0, order: 0, found: Walked::default() };
    walk.run(&content, Arc::new(page.resources.clone()), Matrix::identity(), Paint::default(), 0);
    walk.found
}

/// Whether what a form or a pattern draws goes past what is walked of a page, a pattern counted as
/// many times as it is laid over itself: what draws would follow it to the end.
fn endless(doc: &Document, page: &pdfboss_core::Page, stream: &Stream) -> bool {
    let pattern = int(doc, &stream.dict, "PatternType") == Some(1);
    if !pattern && stream.dict.get_name("Subtype").is_none_or(|n| n.0 != "Form") {
        return false;
    }
    let Ok(content) = doc.stream_data(stream) else { return false };
    let own = stream.dict.get("Resources").and_then(|r| doc.resolve(r).ok()).and_then(|r| r.as_dict().cloned()).unwrap_or_else(|| page.resources.clone());
    let mut walk = Walk { doc, oc: doc.oc_state(), page: page.index, crop: page.crop_box.normalize(), forms: 0, content: 0, order: 0, found: Walked::default() };
    walk.run(&content, Arc::new(own), Matrix::identity(), Paint::default(), 0);
    // a pattern's cell wider than the step it is repeated at lies over its neighbours
    let number = |v: &Object| doc.resolve(v).ok().and_then(|v| v.as_f64());
    let step = |k: &str| stream.dict.get(k).and_then(number).unwrap_or(0.0).abs();
    let cell: Vec<f64> = match stream.dict.get("BBox").and_then(|b| doc.resolve(b).ok()) {
        Some(Object::Array(sides)) if pattern => sides.iter().filter_map(number).collect(),
        _ => Vec::new(),
    };
    let laid = match cell.as_slice() {
        &[x0, y0, x1, y1] => (1.0 + (x1 - x0).abs() / step("XStep")) * (1.0 + (y1 - y0).abs() / step("YStep")),
        _ => 1.0,
    };
    walk.found.beyond || laid * walk.content as f64 > CONTENT as f64
}

/// Whether a page holds something beyond the limits of `bounds.rs`, wherever it is drawn from (the
/// page, its forms, patterns, masks, the letters of a font, its notes): a picture too large, a part
/// that unpacks to too much, a form or a pattern without end. Such a page is not drawn. `seen` are
/// the objects found within them.
pub(super) fn beyond_bounds(doc: &Document, page: &pdfboss_core::Page, seen: &mut HashSet<ObjRef>) -> bool {
    /// The objects of a page looked at, past which it is taken to be made to harm.
    const OBJECTS: usize = 100_000;
    let mut left: Vec<Object> = page.resources.iter().map(|(_, v)| v.clone()).collect();
    left.extend(page.dict().get("Annots").cloned());
    let mut looked = 0usize;
    while let Some(object) = left.pop() {
        looked += 1;
        if looked > OBJECTS {
            return true;
        }
        let object = match object.as_ref() {
            Some(r) if !seen.insert(r) => continue,
            Some(r) => match doc.get(r) {
                Ok(object) => object,
                Err(_) => continue,
            },
            None => object,
        };
        let dict = match object {
            Object::Array(items) => {
                left.extend(items);
                continue;
            }
            Object::Stream(stream) => {
                let size = |k: &str| int(doc, &stream.dict, k).map_or(0, |v| u64::try_from(v).unwrap_or(u64::MAX));
                // (pdfboss stops unpacking at 256 MB, with an error; what draws does not stop. It
                // leaves a JPEG as it is, whatever it was packed in)
                let unpacked = doc.stream_data(&stream);
                if unpacked.is_err() && packed(doc, &stream.dict) {
                    return true;
                }
                if endless(doc, page, &stream) {
                    return true;
                }
                let own = unpacked.ok().and_then(|data| coded_size(&data)).or_else(|| coded_size(&stream.data)).unwrap_or_default();
                for (w, h) in [(size("Width"), size("Height")), own] {
                    if w > u64::from(PICTURE_SIDE) || h > u64::from(PICTURE_SIDE) || w * h * 4 > PICTURE_BYTES {
                        return true;
                    }
                }
                stream.dict
            }
            Object::Dict(dict) => dict,
            _ => continue,
        };
        // (not back up to the page, nor on to where a note leads)
        left.extend(dict.iter().filter(|(k, _)| !matches!(k.0.as_str(), "Parent" | "P" | "Popup" | "Dest" | "A" | "AA" | "IRT")).map(|(_, v)| v.clone()));
    }
    false
}

/// Whether a stream is packed in a way that can unpack to far more than it takes.
fn packed(doc: &Document, dict: &Dict) -> bool {
    let is = |f: &Object| f.as_name().is_some_and(|n| matches!(n.0.as_str(), "FlateDecode" | "Fl" | "LZWDecode" | "LZW" | "RunLengthDecode" | "RL"));
    match dict.get("Filter").and_then(|f| doc.resolve(f).ok()) {
        Some(Object::Array(filters)) => filters.iter().any(|f| doc.resolve(f).is_ok_and(|f| is(&f))),
        Some(filter) => is(&filter),
        None => false,
    }
}

/// The size a JPEG or a JPEG 2000 says it has itself, whatever its dictionary says.
fn coded_size(data: &[u8]) -> Option<(u64, u64)> {
    if data.starts_with(&[0xFF, 0xD8]) {
        let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Jpeg).into_dimensions().ok()?;
        return Some((w.into(), h.into()));
    }
    // the start of the codestream and its SIZ segment, the first of it: after the length and the
    // capabilities (2 bytes each), the width and the height
    if !data.starts_with(&[0xFF, 0x4F]) && !data.get(4..8).is_some_and(|b| b == b"jP  ") {
        return None;
    }
    let at = data.windows(4).position(|w| w == [0xFF, 0x4F, 0xFF, 0x51])? + 8;
    let number = |at: usize| data.get(at..at + 4).map(|b| u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]])));
    Some((number(at)?, number(at + 4)?))
}

/// What the page's graphics state (`gs`) does to what is painted, beside where it goes.
#[derive(Clone, Copy, Default)]
struct Paint {
    /// Painted with less than its whole colour (`/ca`).
    faint: bool,
    /// Mixed with what is under it (`/BM`).
    blended: bool,
    /// Under a mask (`/SMask`).
    masked: bool,
    /// Drawn within a group that is itself any of these: nothing in the group undoes it.
    within: bool,
}

impl Paint {
    fn see_through(self) -> bool {
        self.faint || self.blended || self.masked || self.within
    }

    /// The state once the parameters `set` (an entry of `/ExtGState`) are taken: what they do not
    /// name stays as it was.
    fn with(mut self, doc: &Document, set: &Dict) -> Paint {
        let value = |key: &str| set.get(key).and_then(|v| doc.resolve(v).ok());
        let named = |v: &Object, names: &[&str]| v.as_name().is_some_and(|n| names.contains(&n.0.as_str()));
        if let Some(alpha) = value("ca") {
            self.faint = alpha.as_f64().is_none_or(|a| a < 1.0);
        }
        if let Some(mode) = value("BM") {
            // (a list of modes: the first one the reader knows, so any other than "Normal" may be it)
            let plain = |v: &Object| named(v, &["Normal", "Compatible"]);
            self.blended = match &mode {
                Object::Array(modes) => !modes.iter().all(|m| doc.resolve(m).is_ok_and(|m| plain(&m))),
                mode => !plain(mode),
            };
        }
        if let Some(mask) = value("SMask") {
            self.masked = !named(&mask, &["None"]);
        }
        self
    }
}

struct Walk<'a> {
    doc: &'a Document,
    /// The optional layers the document turns off.
    oc: Option<OcState>,
    page: usize,
    crop: Rect,
    forms: usize,
    /// The bytes of content walked so far.
    content: usize,
    /// What has been drawn so far: pictures, paths and text.
    order: usize,
    found: Walked,
}

impl Walk<'_> {
    /// Walks a content stream (the page's or a form's) drawn with `ctm`, painted as `paint` says.
    fn run(&mut self, content: &[u8], resources: Arc<Dict>, mut ctm: Matrix, mut paint: Paint, depth: usize) {
        let doc = self.doc;
        self.content = self.content.saturating_add(content.len());
        if self.content > CONTENT {
            (self.found.partial, self.found.beyond) = (true, true);
            return;
        }
        let named = |kind: &str| resources.get(kind).and_then(|x| doc.resolve(x).ok()).and_then(|x| x.as_dict().cloned()).unwrap_or_default();
        let (xobjects, states) = (named("XObject"), named("ExtGState"));
        let chain = [resources.clone()];
        let mut saved: Vec<(Matrix, Paint)> = Vec::new();
        // for each marked-content sequence open, whether it hides what it holds
        let mut hidden: Vec<bool> = Vec::new();
        let mut ops = ContentOps::new(content);
        loop {
            let op = match ops.next_op() {
                Ok(Some((op, _))) => op,
                Ok(None) => break,
                // (content that does not read past some point: what was read before it is kept)
                Err(_) => {
                    self.found.partial = true;
                    break;
                }
            };
            let hiding = hidden.last().copied().unwrap_or(false);
            match op {
                Op::Save => saved.push((ctm, paint)),
                Op::Restore => (ctm, paint) = saved.pop().unwrap_or((ctm, paint)),
                Op::SetExtGState(name) => {
                    if let Some(set) = states.get(&name.0).and_then(|s| doc.resolve(s).ok()).and_then(|s| s.as_dict().cloned()) {
                        paint = paint.with(doc, &set);
                    }
                }
                Op::Concat(m) => ctm = m.concat(ctm),
                Op::BeginMarkedContent(_) => hidden.push(hiding),
                Op::BeginMarkedContentProps(tag, props) => {
                    let off = tag.0 == "OC" && self.oc.as_ref().is_some_and(|oc| !block_on(oc.props_visible_with(&Immediate(doc), &chain, &props)));
                    hidden.push(hiding || off);
                }
                Op::EndMarkedContent => {
                    hidden.pop();
                }
                Op::XObject(name) if !hiding => {
                    let Some(value) = xobjects.get(&name.0) else { continue };
                    let Ok(Object::Stream(stream)) = doc.resolve(value) else {
                        self.found.partial = true;
                        continue;
                    };
                    if !self.visible(stream.dict.get("OC")) {
                        continue;
                    }
                    match stream.dict.get_name("Subtype").map(|n| n.0.as_str()) {
                        Some("Image") => {
                            let source = match value.as_ref() {
                                Some(r) => Source::Object(r),
                                None => Source::Own(stream.clone()),
                            };
                            self.image(&stream, source, ctm, paint);
                        }
                        Some("Form") if depth < FORM_DEPTH && self.forms < FORMS => {
                            self.forms += 1;
                            let matrix = stream.dict.get("Matrix").and_then(|m| doc.resolve(m).ok()).and_then(|m| matrix_of(&m)).unwrap_or(Matrix::identity());
                            let own = stream.dict.get("Resources").and_then(|r| doc.resolve(r).ok()).and_then(|r| r.as_dict().cloned()).map(Arc::new);
                            // (a form whose content is a picture's codestream holds no operators)
                            if last_filter(doc, &stream.dict).is_some_and(|f| pdfboss_core::filters::is_image_codec(&f)) {
                                continue;
                            }
                            let Ok(content) = doc.stream_data(&stream) else {
                                self.found.partial = true;
                                continue;
                            };
                            // (a group is painted as one thing under the state in force, and starts anew inside)
                            let inside = if stream.dict.get("Group").is_some() { Paint { within: paint.see_through(), ..Paint::default() } } else { paint };
                            self.run(&content, own.unwrap_or_else(|| resources.clone()), matrix.concat(ctm), inside, depth + 1);
                        }
                        // (too many forms, or too deep)
                        Some("Form") => (self.found.partial, self.found.beyond) = (true, true),
                        _ => {}
                    }
                }
                Op::InlineImage(image) if !hiding => self.inline(image, &resources, ctm, paint),
                Op::Stroke | Op::CloseStroke | Op::Fill | Op::FillEvenOdd | Op::FillStroke | Op::FillStrokeEvenOdd | Op::CloseFillStroke | Op::CloseFillStrokeEvenOdd | Op::Shading(_) if !hiding => {
                    self.order += 1;
                    self.found.last_paint = Some(self.order);
                }
                Op::ShowText(_) | Op::ShowTextAdjusted(_) | Op::NextLineShowText(_) | Op::NextLineShowTextSpaced(..) if !hiding => {
                    self.order += 1;
                    self.found.last_text = Some(self.order);
                }
                _ => {}
            }
        }
    }

    fn visible(&self, gate: Option<&Object>) -> bool {
        match (&self.oc, gate) {
            (Some(oc), Some(gate)) => block_on(oc.visible_with(&Immediate(self.doc), gate)),
            _ => true,
        }
    }

    fn inline(&mut self, image: ImageParams, resources: &Dict, ctm: Matrix, paint: Paint) {
        let mut dict = image.dict;
        // a colour space named in the resources rather than written out
        if let Some(Object::Name(name)) = dict.get("ColorSpace")
            && Base::named(&name.0).is_none()
            && let Some(space) = resources.get("ColorSpace").and_then(|c| self.doc.resolve(c).ok()).and_then(|c| c.as_dict().and_then(|d| d.get(&name.0).cloned()))
        {
            dict.insert(Name("ColorSpace".into()), space);
        }
        let key = hash(&image.data);
        let stream = Stream { dict: dict.clone(), data: image.data };
        self.place(&dict, key, Source::Own(stream), ctm, paint);
    }

    fn image(&mut self, stream: &Stream, source: Source, ctm: Matrix, paint: Paint) {
        self.place(&stream.dict, hash(&stream.data), source, ctm, paint);
    }

    fn place(&mut self, dict: &Dict, key: u64, source: Source, ctm: Matrix, paint: Paint) {
        // a picture fills the unit square of the space it is drawn in
        let Some(r) = Rect::new(0.0, 0.0, 1.0, 1.0).transform(ctm).intersect(self.crop) else { return };
        let crop = self.crop;
        let size = |k: &str| int(self.doc, dict, k).and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        let stencil = dict.get("ImageMask").and_then(|m| self.doc.resolve(m).ok()).and_then(|m| m.as_bool()).unwrap_or(false);
        // (a mask that cannot be read is one still; `null` is none)
        let masked = ["SMask", "Mask"].iter().any(|k| dict.get(k).is_some_and(|m| !matches!(self.doc.resolve(m), Ok(Object::Null))));
        self.order += 1;
        self.found.drawn.push(Drawn {
            page: self.page,
            left: r.x0 - crop.x0,
            top: crop.y1 - r.y1,
            right: r.x1 - crop.x0,
            bottom: crop.y1 - r.y0,
            share: r.width() * r.height() / (crop.width() * crop.height()),
            width_share: r.width() / crop.width(),
            width: size("Width"),
            height: size("Height"),
            stencil,
            see_through: masked || paint.see_through(),
            key,
            ctm,
            order: self.order,
            source,
        });
    }
}

fn hash(data: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(data);
    hasher.finish()
}

fn int(doc: &Document, dict: &Dict, key: &str) -> Option<i64> {
    dict.get(key).and_then(|v| doc.resolve(v).ok()).and_then(|v| v.as_int())
}

fn matrix_of(m: &Object) -> Option<Matrix> {
    let v: Vec<f32> = m.as_array()?.iter().filter_map(|n| n.as_f64()).map(|n| n as f32).collect();
    let &[a, b, c, d, e, f] = v.as_slice() else { return None };
    Some(Matrix { a, b, c, d, e, f })
}

/// The last filter of a stream: the codec its bytes are still in when it is an image codec.
fn last_filter(doc: &Document, dict: &Dict) -> Option<String> {
    match doc.resolve(dict.get("Filter")?).ok()? {
        Object::Name(n) => Some(n.0),
        Object::Array(a) => a.iter().rev().find_map(|f| doc.resolve(f).ok().and_then(|f| f.as_name().map(|n| n.0.clone()))),
        _ => None,
    }
}

// ------------------------------------------------------------------ reading a picture

/// The colours of a picture's samples.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Base {
    Gray,
    Rgb,
    Cmyk,
}

impl Base {
    fn named(name: &str) -> Option<Base> {
        match name {
            "DeviceGray" | "G" | "CalGray" => Some(Base::Gray),
            "DeviceRGB" | "RGB" | "CalRGB" => Some(Base::Rgb),
            "DeviceCMYK" | "CMYK" => Some(Base::Cmyk),
            _ => None,
        }
    }

    fn components(self) -> usize {
        match self {
            Base::Gray => 1,
            Base::Rgb => 3,
            Base::Cmyk => 4,
        }
    }

    /// Grey stays grey; colours are written as RGB.
    fn channels(self) -> usize {
        if self == Base::Gray { 1 } else { 3 }
    }

    /// One pixel's colour, `v` its components on 0–255.
    fn push(self, out: &mut Vec<u8>, v: &[u8]) {
        match self {
            Base::Gray => out.push(v[0]),
            Base::Rgb => out.extend_from_slice(&v[..3]),
            Base::Cmyk => {
                // as bounds.rs turns the colours of a CMYK JPEG
                let k = 255 - u32::from(v[3]);
                out.extend(v[..3].iter().map(|&c| ((255 - u32::from(c)) * k / 255) as u8));
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Colours {
    Direct(Base),
    /// A palette of colours of `base`, `high` the last index.
    Indexed {
        base: Base,
        high: usize,
        palette: Vec<u8>,
    },
}

impl Colours {
    fn components(&self) -> usize {
        match self {
            Colours::Direct(base) => base.components(),
            Colours::Indexed { .. } => 1,
        }
    }

    fn channels(&self) -> usize {
        match self {
            Colours::Direct(base) | Colours::Indexed { base, .. } => base.channels(),
        }
    }
}

/// The colour space of a picture, when it is one whose colours are known here: grey, RGB and CMYK
/// (calibrated or with an ICC profile alike), and a palette of them.
fn colours(doc: &Document, space: &Object) -> Option<Colours> {
    match doc.resolve(space).ok()? {
        Object::Name(n) => Base::named(&n.0).map(Colours::Direct),
        Object::Array(a) => {
            let family = a.first()?.as_name()?.0.clone();
            match family.as_str() {
                "ICCBased" => {
                    let profile = doc.resolve(a.get(1)?).ok()?;
                    match profile.as_stream()?.dict.get_int("N")? {
                        1 => Some(Colours::Direct(Base::Gray)),
                        3 => Some(Colours::Direct(Base::Rgb)),
                        4 => Some(Colours::Direct(Base::Cmyk)),
                        _ => None,
                    }
                }
                "CalGray" | "CalRGB" => Base::named(&family).map(Colours::Direct),
                "Indexed" | "I" => {
                    let Colours::Direct(base) = colours(doc, a.get(1)?)? else { return None };
                    let high = usize::try_from(doc.resolve(a.get(2)?).ok()?.as_int()?).ok()?.min(255);
                    let palette = match doc.resolve(a.get(3)?).ok()? {
                        Object::String(s) => s,
                        Object::Stream(s) => doc.stream_data(&s).ok()?,
                        _ => return None,
                    };
                    Some(Colours::Indexed { base, high, palette })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A picture drawn, read: its media type and bytes. None when it cannot be read, is beyond the
/// limits, or is of a kind e-readers do not show.
pub(super) fn read(doc: &Document, d: &Drawn) -> Option<(&'static str, Vec<u8>)> {
    let fetched;
    let stream = match &d.source {
        Source::Object(r) => {
            fetched = doc.get(*r).ok()?;
            fetched.as_stream()?
        }
        Source::Own(s) => s,
    };
    let (w, h) = (d.width, d.height);
    // (four bytes a pixel: colours and transparency, the most a picture is made of here)
    if w == 0 || h == 0 || w > PICTURE_SIDE || h > PICTURE_SIDE || u64::from(w) * u64::from(h) * 4 > PICTURE_BYTES {
        return None;
    }
    let dict = &stream.dict;
    let filter = last_filter(doc, dict);
    let space = dict.get("ColorSpace");
    let colours = space.and_then(|s| colours(doc, s));
    match filter.as_deref() {
        Some("JPXDecode") => None,
        Some("DCTDecode" | "DCT") => {
            let data = doc.stream_data(stream).ok()?;
            if !data.starts_with(&[0xFF, 0xD8, 0xFF]) {
                return None;
            }
            match (space, colours) {
                // (a JPEG says its colours itself)
                (None, _) | (_, Some(Colours::Direct(Base::Gray | Base::Rgb))) => Some(("image/jpeg", data)),
                (_, Some(Colours::Direct(Base::Cmyk))) => {
                    let rgb = crate::convert::bounds::picture(&data).ok()?.to_rgb8();
                    let mut out = Vec::new();
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&rgb).ok()?;
                    Some(("image/jpeg", out))
                }
                _ => None,
            }
        }
        _ => {
            let fax = filter.as_deref().is_some_and(|f| matches!(f, "CCITTFaxDecode" | "CCF" | "JBIG2Decode"));
            let bpc = int(doc, dict, "BitsPerComponent").unwrap_or(if fax { 1 } else { 8 });
            let colours = match colours {
                Some(c) => c,
                None if space.is_none() && bpc == 1 => Colours::Direct(Base::Gray),
                None => return None,
            };
            let samples = doc.stream_data(stream).ok()?;
            let pixels = pixels(&samples, w, h, u32::try_from(bpc).ok()?, &colours, inverted(doc, dict))?;
            let alpha = soft_mask(doc, dict, w, h);
            encode(pixels, colours.channels(), alpha, w, h)
        }
    }
}

/// `/Decode [1 0 …]`: the samples are read the other way round (0 is white).
fn inverted(doc: &Document, dict: &Dict) -> bool {
    let Some(Ok(Object::Array(decode))) = dict.get("Decode").map(|d| doc.resolve(d)) else { return false };
    matches!((decode.first().and_then(Object::as_f64), decode.get(1).and_then(Object::as_f64)), (Some(a), Some(b)) if a > b)
}

/// The transparency of a picture from its soft mask, when it has the picture's size and something
/// in it is transparent.
fn soft_mask(doc: &Document, dict: &Dict, w: u32, h: u32) -> Option<Vec<u8>> {
    let mask = doc.resolve(dict.get("SMask")?).ok()?;
    let mask = mask.as_stream()?;
    let size = |k: &str| int(doc, &mask.dict, k).and_then(|v| u32::try_from(v).ok());
    if size("Width")? != w || size("Height")? != h || last_filter(doc, &mask.dict).is_some_and(|f| pdfboss_core::filters::is_image_codec(&f)) {
        return None;
    }
    let bpc = u32::try_from(int(doc, &mask.dict, "BitsPerComponent").unwrap_or(8)).ok()?;
    let samples = doc.stream_data(mask).ok()?;
    let alpha = pixels(&samples, w, h, bpc, &Colours::Direct(Base::Gray), inverted(doc, &mask.dict))?;
    (!alpha.iter().all(|&a| a == 255)).then_some(alpha)
}

/// The samples of a picture as 8-bit grey or RGB pixels, row after row. None when there are fewer
/// samples than its size says.
fn pixels(samples: &[u8], w: u32, h: u32, bpc: u32, colours: &Colours, invert: bool) -> Option<Vec<u8>> {
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let (w, h, bpc) = (w as usize, h as usize, bpc as usize);
    let n = colours.components();
    let row = (w * n * bpc).div_ceil(8);
    if samples.len() < row.checked_mul(h)? {
        return None;
    }
    let mut out = Vec::with_capacity(w * h * colours.channels());
    // grey or RGB, a byte each: the rows as they are
    if bpc == 8 && !invert && matches!(colours, Colours::Direct(Base::Gray | Base::Rgb)) {
        for line in samples.chunks_exact(row).take(h) {
            out.extend_from_slice(&line[..w * n]);
        }
        return Some(out);
    }
    // the sample `i` of a row, as stored (of 16 bits, the higher 8)
    let sample = |line: &[u8], i: usize| -> u32 {
        match bpc {
            8 => u32::from(line[i]),
            16 => u32::from(line[2 * i]),
            _ => {
                let bit = i * bpc;
                u32::from(line[bit / 8] >> (8 - bpc - bit % 8)) & ((1 << bpc) - 1)
            }
        }
    };
    let top = if bpc == 16 { 255 } else { (1u32 << bpc) - 1 };
    let mut v = [0u8; 4];
    for line in samples.chunks_exact(row).take(h) {
        for x in 0..w {
            match colours {
                Colours::Direct(base) => {
                    for (c, value) in v.iter_mut().enumerate().take(n) {
                        let s = (sample(line, x * n + c) * 255 / top) as u8;
                        *value = if invert { 255 - s } else { s };
                    }
                    base.push(&mut out, &v);
                }
                Colours::Indexed { base, high, palette } => {
                    let m = base.components();
                    let i = (sample(line, x) as usize).min(*high);
                    // (an index past the palette's end: black)
                    const BLACK: &[u8] = &[0, 0, 0, 255];
                    let entry = palette.get(i * m..(i + 1) * m).unwrap_or(if *base == Base::Cmyk { BLACK } else { &BLACK[..m] });
                    base.push(&mut out, entry);
                }
            }
        }
    }
    Some(out)
}

/// Pixels made into a PNG, or a JPEG when that is smaller and nothing is transparent.
fn encode(pixels: Vec<u8>, channels: usize, alpha: Option<Vec<u8>>, w: u32, h: u32) -> Option<(&'static str, Vec<u8>)> {
    use image::{ExtendedColorType, ImageEncoder};
    let (data, colour) = match alpha {
        None => (pixels, if channels == 1 { ExtendedColorType::L8 } else { ExtendedColorType::Rgb8 }),
        Some(alpha) => {
            let mut data = Vec::with_capacity(pixels.len() + alpha.len());
            for (pixel, a) in pixels.chunks_exact(channels).zip(alpha) {
                data.extend_from_slice(pixel);
                data.push(a);
            }
            (data, if channels == 1 { ExtendedColorType::La8 } else { ExtendedColorType::Rgba8 })
        }
    };
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(&data, w, h, colour).ok()?;
    // a photograph, which a PNG keeps poorly
    if matches!(colour, ExtendedColorType::L8 | ExtendedColorType::Rgb8) && png.len() as u64 > u64::from(w) * u64::from(h) {
        let mut jpeg = Vec::new();
        let made = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85).encode(&data, w, h, colour);
        if made.is_ok() && jpeg.len() < png.len() {
            return Some(("image/jpeg", jpeg));
        }
    }
    Some(("image/png", png))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_samples_of_every_kind() {
        // one bit a pixel, 0 black
        assert_eq!(pixels(&[0b1010_0000], 3, 1, 1, &Colours::Direct(Base::Gray), false), Some(vec![255, 0, 255]));
        // the other way round
        assert_eq!(pixels(&[0b1010_0000], 3, 1, 1, &Colours::Direct(Base::Gray), true), Some(vec![0, 255, 0]));
        // rows padded to a byte
        assert_eq!(pixels(&[0b1000_0000, 0b0100_0000], 2, 2, 1, &Colours::Direct(Base::Gray), false), Some(vec![255, 0, 0, 255]));
        // a palette of two RGB colours, four bits an index
        let palette = Colours::Indexed { base: Base::Rgb, high: 1, palette: vec![255, 0, 0, 0, 0, 255] };
        assert_eq!(pixels(&[0x01], 2, 1, 4, &palette, false), Some(vec![255, 0, 0, 0, 0, 255]));
        // CMYK made RGB
        assert_eq!(pixels(&[0, 255, 255, 0], 1, 1, 8, &Colours::Direct(Base::Cmyk), false), Some(vec![255, 0, 0]));
        // 16 bits a sample
        assert_eq!(pixels(&[0x80, 0x00, 0xFF, 0xFF], 2, 1, 16, &Colours::Direct(Base::Gray), false), Some(vec![0x80, 0xFF]));
        // fewer samples than the size says
        assert_eq!(pixels(&[1, 2, 3], 2, 1, 8, &Colours::Direct(Base::Rgb), false), None);
    }

    #[test]
    fn makes_pngs_with_their_transparency() {
        let (media_type, png) = encode(vec![10, 20, 30, 40], 1, Some(vec![0, 255, 255, 0]), 2, 2).expect("encoded");
        assert_eq!(media_type, "image/png");
        let back = image::load_from_memory(&png).expect("a picture").to_luma_alpha8();
        assert_eq!(back.as_raw(), &[10, 0, 20, 255, 30, 255, 40, 0]);
    }

    fn block(page: usize, y: f32, text: &str) -> Block {
        Block { kind: Kind::Para, html: text.to_string(), text: text.to_string(), page, y, spaced: false }
    }

    #[test]
    fn puts_pictures_where_they_stand() {
        let mut flow = Flow { blocks: vec![block(0, 100.0, "one"), block(0, 400.0, "two"), block(1, 50.0, "three")], indented: false };
        let picture = |page: usize, top: f32| Picture { page, top, width: 0.5, media_type: "image/png", data: vec![page as u8] };
        let mut book = Book::default();
        // (out of order: they are put in order)
        place(&mut book, &mut flow, vec![picture(2, 10.0), picture(0, 200.0), picture(1, 10.0)]);
        let order: Vec<&str> = flow.blocks.iter().map(|b| if b.kind == Kind::Picture { "picture" } else { b.text.as_str() }).collect();
        assert_eq!(order, ["one", "picture", "two", "picture", "three", "picture"]);
        assert_eq!(book.items.len(), 3);
        assert!(flow.blocks[1].html.contains("src=\"../images/picture0001.png\"") && flow.blocks[1].html.contains("width: 50%"), "{}", flow.blocks[1].html);
    }
}
