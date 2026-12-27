//! The white page around a cover: a cover that came as a page (the first page of a PDF drawn as a
//! picture, a cover padded with white to make a square) holds the cover and, around it, white that
//! is not of the cover. "Sharper cover" (`enhance.rs`) leaves that white out before it measures and
//! enlarges the cover: measured with it, a sharp cover reads as a blurry one (the white holds no
//! detail), and enlarged with it, the cover stays as small in its picture as it was.
//!
//! A cover drawn on white by its publisher must stay as it is, so the white is left out only when
//! the picture reads as a page:
//!
//! - the white is the picture's edge, and at least `KEPT_MOST` of the picture is kept out: a
//!   cover's own white surround is narrower than that;
//! - what is kept is a rectangle: of its sides that had white beyond them, at least two end in a
//!   straight line, as the edge of a picture does, and one at most does not (a title that stands
//!   on the cover's own white). Words and a drawing on white end in no straight line;
//! - nothing that is not white is ever left out: what is kept holds every pixel that is clearly
//!   not of the page.
//!
//! The cover's own white is seldom the page's exactly (254 where the page is 255, in the cover
//! this was written for): on a page that is one flat white, a side is taken as far as that
//! difference goes, which finds the edge of a cover that fades to white.
//!
//! A cover made wider or taller with two bands, to give it another shape, is the other case: the
//! bands are narrow (less than what a page leaves out), and they may be black as well as white. A
//! black edge is far more often the cover's own than a white one (a quarter of a library's covers
//! are drawn on black), so black is read by this rule alone, and the rule is a strict one:
//!
//! - two bands, on two opposite sides, as wide as each other, each `BAND_LEAST` of the picture at
//!   least (a narrower one is the line a frame leaves, or not worth a new picture);
//! - the cover goes from edge to edge the other way, and its four sides are straight lines: a
//!   cover with a frame drawn on black, or a band at its top alone, is left as it is.

use image::RgbImage;

/// The page is white when its edge is at least this light, in each colour.
const WHITE: u8 = 235;
/// Two bands are black when the edge is at most this dark, in each colour.
const BLACK: u8 = 20;
/// A pixel is clearly not of the page when a colour of it is further than this from the page's.
const APART: u8 = 12;
/// A line holds something of the cover from this share of its pixels (a speck of dust is not the
/// cover), two pixels at least.
const SPECK: f64 = 0.002;
/// A side ends in a straight line when this share of it, at least, is not the page's white.
const STRAIGHT: f64 = 0.7;
/// The white is left out when what is kept is at most this share of the picture.
const KEPT_MOST: f64 = 0.7;
/// Each of two bands is this share of the picture's width (or height) at least.
const BAND_LEAST: f64 = 0.04;
/// The page is one flat white when this share of its edge, at least, is the same white exactly (a
/// scanned page has grain: no two pixels alike).
const FLAT: f64 = 0.9;
/// No picture, and nothing kept, smaller than this on a side.
const SMALLEST: u32 = 32;

/// The part of a picture that is the cover, once the white page around it (or its two bands) is
/// left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The picture and the page it is read against.
struct Page<'a> {
    image: &'a RgbImage,
    /// The page's white, or the black of two bands.
    colour: [u8; 3],
    /// A pixel further than this from the page's colour is taken for the cover's.
    tint: u8,
}

impl Page<'_> {
    /// How far a pixel is from the page's colour, in the channel that is furthest.
    fn far(&self, x: u32, y: u32) -> u8 {
        let pixel = self.image.get_pixel(x, y).0;
        (0..3).map(|c| pixel[c].abs_diff(self.colour[c])).max().unwrap_or(0)
    }

    /// Of a line of pixels: the share that is not the page's white, and how far they are from it
    /// on average.
    fn line(&self, pixels: impl Iterator<Item = (u32, u32)>) -> (f64, f64) {
        let (mut n, mut tinted, mut sum) = (0u32, 0u32, 0u64);
        for (x, y) in pixels {
            let far = self.far(x, y);
            n += 1;
            tinted += u32::from(far > self.tint);
            sum += u64::from(far);
        }
        if n == 0 { (0.0, 0.0) } else { (f64::from(tinted) / f64::from(n), sum as f64 / f64::from(n)) }
    }

    fn row(&self, y: u32, (x0, x1): (u32, u32)) -> (f64, f64) {
        self.line((x0..x1).map(|x| (x, y)))
    }

    fn column(&self, x: u32, (y0, y1): (u32, u32)) -> (f64, f64) {
        self.line((y0..y1).map(|y| (x, y)))
    }
}

/// What the picture's edge says of the page.
struct Edge {
    colour: [u8; 3],
    /// One flat colour (a scanned page has grain).
    flat: bool,
    /// Black: only two bands are looked for.
    dark: bool,
}

/// The white of the page (or the black of two bands), read on the picture's edge: None when the
/// edge is neither (a quarter of it at least: a cover may reach the edge on some sides).
fn page_colour(image: &RgbImage) -> Option<Edge> {
    let (w, h) = image.dimensions();
    let edge = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((1..h - 1).flat_map(|y| [(0, y), (w - 1, y)]));
    let mut n = 0usize;
    let (mut light, mut black): (Vec<[u8; 3]>, Vec<[u8; 3]>) = (Vec::new(), Vec::new());
    for (x, y) in edge {
        let pixel = image.get_pixel(x, y).0;
        n += 1;
        if pixel.iter().all(|c| *c >= WHITE) {
            light.push(pixel);
        } else if pixel.iter().all(|c| *c <= BLACK) {
            black.push(pixel);
        }
    }
    let dark = light.len() * 4 < n;
    let of_it = if dark { black } else { light };
    if of_it.len() * 4 < n {
        return None;
    }
    let middle = |c: usize| {
        let mut of: Vec<u8> = of_it.iter().map(|pixel| pixel[c]).collect();
        of.sort_unstable();
        of[of.len() / 2]
    };
    let colour = [middle(0), middle(1), middle(2)];
    let same = of_it.iter().filter(|pixel| **pixel == colour).count();
    Some(Edge { colour, flat: same as f64 >= FLAT * of_it.len() as f64, dark })
}

/// The first and the last line that hold something of the cover (the last, one past it).
fn span(counts: &[u32], across: u32) -> Option<(u32, u32)> {
    let least = ((f64::from(across) * SPECK).round() as u32).max(2);
    let first = counts.iter().position(|n| *n >= least)?;
    let last = counts.iter().rposition(|n| *n >= least)?;
    Some((first as u32, last as u32 + 1))
}

/// One side of what is kept: a straight line, as the edge of a picture, or not.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// The picture's own edge: there was no white beyond it.
    Edge,
    Straight,
    Ragged,
}

/// The cover in a picture that holds it on a white page, or between two bands; None for a picture
/// that is the cover (see the head of this file for what tells them apart).
pub fn found(image: &RgbImage) -> Option<Kept> {
    let (w, h) = image.dimensions();
    if w < 2 * SMALLEST || h < 2 * SMALLEST {
        return None;
    }
    let Edge { colour, flat, dark } = page_colour(image)?;
    let mut page = Page { image, colour, tint: APART };

    // what is clearly not of the page: all of it is kept
    let (mut rows, mut columns) = (vec![0u32; h as usize], vec![0u32; w as usize]);
    for y in 0..h {
        for x in 0..w {
            if page.far(x, y) > APART {
                rows[y as usize] += 1;
                columns[x as usize] += 1;
            }
        }
    }
    let (mut x0, mut x1) = span(&columns, h)?;
    let (mut y0, mut y1) = span(&rows, w)?;
    let too_much = |x0: u32, x1: u32, y0: u32, y1: u32| f64::from(x1 - x0) * f64::from(y1 - y0) > KEPT_MOST * f64::from(w) * f64::from(h);
    // a page leaves out much of the picture, and is white; anything else is two bands, or nothing
    let on_a_page = !dark && !too_much(x0, x1, y0, y1);

    // each side: the best of its first lines says whether it ends in a straight line
    #[derive(Clone, Copy)]
    enum At {
        Top,
        Bottom,
        Left,
        Right,
    }
    let close = |length: u32| (length / 200).max(3).min(length);
    let straight = |page: &Page, at: At, (x0, x1, y0, y1): (u32, u32, u32, u32)| {
        let (across, down) = (close(x1 - x0), close(y1 - y0));
        let best = |shares: &mut dyn Iterator<Item = f64>| shares.fold(0.0, f64::max);
        let share = match at {
            At::Top => best(&mut (y0..y0 + down).map(|y| page.row(y, (x0, x1)).0)),
            At::Bottom => best(&mut (y1 - down..y1).map(|y| page.row(y, (x0, x1)).0)),
            At::Left => best(&mut (x0..x0 + across).map(|x| page.column(x, (y0, y1)).0)),
            At::Right => best(&mut (x1 - across..x1).map(|x| page.column(x, (y0, y1)).0)),
        };
        share >= STRAIGHT
    };

    // on a page that is one flat white, the least difference is the cover's: a side is taken as
    // far as it goes, unless what is clearly not white ends in a straight line already (that line
    // is the cover's edge, and what is beyond it a halo left by the picture's compression)
    if on_a_page && flat {
        let clear = (x0, x1, y0, y1);
        let walk = [At::Top, At::Bottom, At::Left, At::Right].map(|at| !straight(&page, at, clear));
        page.tint = 0;
        while walk[0] && y0 > 0 && page.row(y0 - 1, (x0, x1)).0 >= 0.5 {
            y0 -= 1;
        }
        while walk[1] && y1 < h && page.row(y1, (x0, x1)).0 >= 0.5 {
            y1 += 1;
        }
        while walk[2] && x0 > 0 && page.column(x0 - 1, (y0, y1)).0 >= 0.5 {
            x0 -= 1;
        }
        while walk[3] && x1 < w && page.column(x1, (y0, y1)).0 >= 0.5 {
            x1 += 1;
        }
    }

    let side = |white_beyond: bool, at: At| {
        if !white_beyond {
            Side::Edge
        } else if straight(&page, at, (x0, x1, y0, y1)) {
            Side::Straight
        } else {
            Side::Ragged
        }
    };
    let (top, bottom, left, right) = (side(y0 > 0, At::Top), side(y1 < h, At::Bottom), side(x0 > 0, At::Left), side(x1 < w, At::Right));
    let sides = [top, bottom, left, right];
    let straight_sides = sides.iter().filter(|s| **s == Side::Straight).count();
    let ragged = sides.iter().filter(|s| **s == Side::Ragged).count();
    if on_a_page {
        if ragged > 1 || straight_sides <= ragged {
            return None;
        }
    } else {
        // two bands: on two opposite sides and no other, as wide as each other, and the cover a
        // rectangle that is filled to its four sides
        let (first, second, of) = match sides {
            [Side::Edge, Side::Edge, Side::Straight, Side::Straight] => (x0, w - x1, w),
            [Side::Straight, Side::Straight, Side::Edge, Side::Edge] => (y0, h - y1, h),
            _ => return None,
        };
        let alike = first.abs_diff(second) <= (first.max(second) / 16).max(2);
        let wide = f64::from(first.min(second)) >= BAND_LEAST * f64::from(of);
        let filled = [At::Top, At::Bottom, At::Left, At::Right].into_iter().all(|at| straight(&page, at, (x0, x1, y0, y1)));
        if !alike || !wide || !filled {
            return None;
        }
    }

    // a straight side's last lines are often half the page's white (the cover was drawn there
    // between two pixels, the picture's compression left a halo): they are left out, or the cover
    // would get a pale line along that side
    const INSIDE: u32 = 3;
    const PALE_LINES: u32 = 8;
    let pale = |line: (f64, f64), inside: (f64, f64)| line.1 < 0.5 * inside.1;
    for _ in 0..PALE_LINES {
        if y1 - y0 <= 2 * INSIDE || x1 - x0 <= 2 * INSIDE {
            break;
        }
        if top == Side::Straight && pale(page.row(y0, (x0, x1)), page.row(y0 + INSIDE, (x0, x1))) {
            y0 += 1;
        }
        if bottom == Side::Straight && pale(page.row(y1 - 1, (x0, x1)), page.row(y1 - 1 - INSIDE, (x0, x1))) {
            y1 -= 1;
        }
        if left == Side::Straight && pale(page.column(x0, (y0, y1)), page.column(x0 + INSIDE, (y0, y1))) {
            x0 += 1;
        }
        if right == Side::Straight && pale(page.column(x1 - 1, (y0, y1)), page.column(x1 - 1 - INSIDE, (y0, y1))) {
            x1 -= 1;
        }
    }

    if (on_a_page && too_much(x0, x1, y0, y1)) || x1 - x0 < SMALLEST || y1 - y0 < SMALLEST {
        return None;
    }
    Some(Kept { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
}

/// The cover without the white page around it, or its two bands; None for a picture that is the
/// cover.
pub fn without(image: &RgbImage) -> Option<RgbImage> {
    let kept = found(image)?;
    Some(image::imageops::crop_imm(image, kept.x, kept.y, kept.w, kept.h).to_image())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    const PAGE: Rgb<u8> = Rgb([255, 255, 255]);

    fn page(w: u32, h: u32) -> RgbImage {
        RgbImage::from_pixel(w, h, PAGE)
    }

    fn fill(image: &mut RgbImage, (x, y, w, h): (u32, u32, u32, u32), colour: [u8; 3]) {
        for py in y..y + h {
            for px in x..x + w {
                image.put_pixel(px, py, Rgb(colour));
            }
        }
    }

    /// A picture of a cover: shades that change from pixel to pixel, none of them white.
    fn picture(image: &mut RgbImage, (x, y, w, h): (u32, u32, u32, u32)) {
        for py in y..y + h {
            for px in x..x + w {
                let v = 40 + ((px * 7 + py * 13) % 150) as u8;
                image.put_pixel(px, py, Rgb([v, v / 2, 200 - v]));
            }
        }
    }

    /// Lines of words: short dark strokes with white between them.
    fn words(image: &mut RgbImage, (x, y, w, h): (u32, u32, u32, u32)) {
        for py in (y..y + h).step_by(12) {
            for px in (x..x + w).step_by(9) {
                fill(image, (px, py, 5.min(x + w - px), 6.min(y + h - py)), [20, 20, 20]);
            }
        }
    }

    fn kept(x: u32, y: u32, w: u32, h: u32) -> Option<Kept> {
        Some(Kept { x, y, w, h })
    }

    #[test]
    fn finds_a_cover_on_a_page() {
        // the first page of a PDF: the cover at the top, in the middle, white around and below
        let mut image = page(620, 876);
        picture(&mut image, (140, 12, 340, 547));
        assert_eq!(found(&image), kept(140, 12, 340, 547));
        assert_eq!(without(&image).map(|cover| cover.dimensions()), Some((340, 547)));

        // a cover padded to a square: it reaches the top and the bottom
        let mut image = page(600, 600);
        picture(&mut image, (100, 0, 400, 600));
        assert_eq!(found(&image), kept(100, 0, 400, 600));

        // white on one side only, a third of the picture
        let mut image = page(400, 900);
        picture(&mut image, (0, 0, 400, 580));
        assert_eq!(found(&image), kept(0, 0, 400, 580));

        // a speck of dust on the page is not the cover
        let mut image = page(620, 876);
        picture(&mut image, (140, 12, 340, 547));
        image.put_pixel(40, 800, Rgb([90, 90, 90]));
        assert_eq!(found(&image), kept(140, 12, 340, 547));
    }

    #[test]
    fn follows_a_cover_that_fades_to_white() {
        // the cover's own white is not the page's exactly: its title stands on it, at the top
        let mut image = page(620, 876);
        fill(&mut image, (140, 12, 340, 547), [254, 254, 254]);
        words(&mut image, (230, 30, 150, 110));
        picture(&mut image, (140, 160, 340, 399));
        assert_eq!(found(&image), kept(140, 12, 340, 547));

        // as white as the page: the title is kept, and the cover's white above it cannot be told
        let mut image = page(620, 876);
        words(&mut image, (230, 30, 150, 110));
        picture(&mut image, (140, 160, 340, 399));
        let found_here = found(&image).unwrap();
        assert_eq!((found_here.x, found_here.w, found_here.y, found_here.y + found_here.h), (140, 340, 30, 559));

        // a page with grain (a scan): only what is clearly not white tells the cover
        let mut seed = 3u32;
        let mut image = RgbImage::from_fn(620, 876, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = 250 + (seed >> 30) as u8;
            Rgb([v, v, v])
        });
        picture(&mut image, (140, 12, 340, 547));
        assert_eq!(found(&image), kept(140, 12, 340, 547));
    }

    #[test]
    fn leaves_out_the_pale_line_of_a_side() {
        // the cover drawn between two pixels: its first and last lines are half the page's white
        let mut image = page(620, 876);
        picture(&mut image, (140, 12, 340, 547));
        fill(&mut image, (139, 12, 1, 547), [240, 236, 238]);
        fill(&mut image, (140, 559, 340, 1), [236, 240, 238]);
        assert_eq!(found(&image), kept(140, 12, 340, 547));
    }

    #[test]
    fn finds_a_cover_between_two_bands() {
        // made wider with two white bands: narrow ones, far less than a page leaves out
        let mut image = page(800, 1000);
        picture(&mut image, (50, 0, 700, 1000));
        assert_eq!(found(&image), kept(50, 0, 700, 1000));

        // made taller with two black bands
        let mut image = RgbImage::from_pixel(600, 900, Rgb([0, 0, 0]));
        picture(&mut image, (0, 60, 600, 780));
        assert_eq!(found(&image), kept(0, 60, 600, 780));

        // made a square with two black bands: wide ones are bands as well
        let mut image = RgbImage::from_pixel(900, 900, Rgb([3, 2, 4]));
        picture(&mut image, (150, 0, 600, 900));
        assert_eq!(found(&image), kept(150, 0, 600, 900));

        // a pixel of difference between the two is the same width
        let mut image = page(800, 1000);
        picture(&mut image, (50, 0, 699, 1000));
        assert_eq!(found(&image), kept(50, 0, 699, 1000));
    }

    #[test]
    fn keeps_a_cover_whose_bands_are_its_own() {
        let black = |w: u32, h: u32| RgbImage::from_pixel(w, h, Rgb([0, 0, 0]));

        // one band wider than the other: a cover is not made wider that way
        let mut image = page(800, 1000);
        picture(&mut image, (50, 0, 660, 1000));
        assert_eq!(found(&image), None);

        // narrow bands: the line a frame leaves
        let mut image = black(700, 1080);
        picture(&mut image, (0, 25, 700, 1030));
        assert_eq!(found(&image), None);

        // a band at the top alone, as a publisher's
        let mut image = black(700, 1100);
        picture(&mut image, (0, 90, 700, 1010));
        assert_eq!(found(&image), None);

        // black on the four sides: a cover drawn on black, however much of it is black
        let mut image = black(700, 1100);
        picture(&mut image, (60, 60, 580, 980));
        assert_eq!(found(&image), None);
        let mut image = black(700, 1100);
        picture(&mut image, (150, 200, 400, 600));
        assert_eq!(found(&image), None);

        // white on the four sides, narrow: a frame
        let mut image = page(800, 1000);
        picture(&mut image, (50, 50, 700, 900));
        assert_eq!(found(&image), None);

        // words in a band: it is the cover's
        let mut image = black(600, 900);
        picture(&mut image, (0, 60, 600, 780));
        fill(&mut image, (200, 20, 200, 12), [230, 230, 230]);
        assert_eq!(found(&image), None);

        // between two bands, a title and a drawing on white: no rectangle filled to its sides
        let mut image = page(800, 1000);
        words(&mut image, (60, 0, 680, 300));
        picture(&mut image, (300, 400, 200, 600));
        assert_eq!(found(&image), None);
    }

    #[test]
    fn keeps_a_cover_drawn_on_white() {
        // a picture that is the cover
        let mut image = page(400, 600);
        picture(&mut image, (0, 0, 400, 600));
        assert_eq!(found(&image), None);

        // words alone, in the middle of a white cover
        let mut image = page(400, 600);
        words(&mut image, (120, 220, 160, 90));
        assert_eq!(found(&image), None);

        // a white cover with a frame near its edge: a narrow surround is the cover's own
        let mut image = page(400, 600);
        for line in [(20, 30, 360, 3), (20, 567, 360, 3), (20, 30, 3, 540), (377, 30, 3, 540)] {
            fill(&mut image, line, [20, 40, 160]);
        }
        words(&mut image, (120, 120, 160, 60));
        assert_eq!(found(&image), None);

        // a title above, a picture, the author below: two sides end in no straight line
        let mut image = page(400, 600);
        words(&mut image, (110, 60, 180, 40));
        picture(&mut image, (90, 140, 220, 300));
        words(&mut image, (130, 480, 140, 30));
        assert_eq!(found(&image), None);

        // a band of colour across a white cover, words above and below it
        let mut image = page(400, 600);
        words(&mut image, (110, 100, 180, 40));
        fill(&mut image, (0, 220, 400, 120), [160, 30, 30]);
        words(&mut image, (130, 420, 140, 30));
        assert_eq!(found(&image), None);

        // a picture low on a white cover, the title above it: the picture's sides are not the
        // whole of the cover's
        let mut image = page(400, 600);
        words(&mut image, (80, 60, 240, 150));
        picture(&mut image, (60, 290, 280, 270));
        assert_eq!(found(&image), None);

        // a dark edge is no page, and a blank picture holds no cover
        let mut image = RgbImage::from_pixel(400, 600, Rgb([10, 10, 10]));
        picture(&mut image, (100, 100, 200, 300));
        assert_eq!(found(&image), None);
        assert_eq!(found(&page(400, 600)), None);
        assert_eq!(found(&page(40, 60)), None);
    }
}
