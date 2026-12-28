//! QR codes in the preview: finding them, and what one asks for.
//!
//! A code is text from a stranger. Nothing here acts on it: [`classify`]
//! only says what a tap could do, and the app shows exactly that first. A
//! link is shown and opened in the same normalized form, so its host is
//! the one the browser goes to; only http and https links open. What a
//! code says is never logged (a Wi-Fi code holds a password, which the
//! `Debug` output leaves out too).

use std::fmt;
use std::time::{Duration, Instant};

use rxing::common::{BitMatrix, DetectorRXingResult};
use rxing::qrcode::cpp_port::{decoder, detector};

/// How often the preview is searched.
pub const SCAN_EVERY: Duration = Duration::from_millis(200);
/// How long a code stays after it was last seen.
pub const FORGET_AFTER: Duration = Duration::from_millis(2500);
/// The side of the picture that is searched, at most.
const SEARCH_SIDE: f64 = 560.0;

/// The part of a frame that is searched: its corners in the frame (0..1),
/// clockwise from what is the top left to the person holding the phone.
/// Codes hidden in pictures are only found upright.
pub type Area = [(f64, f64); 4];

/// A small grayscale copy of a frame.
pub struct Gray {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl Gray {
    /// Cut `area` out of a 32-bit frame (blue, green, red, unused).
    /// None when the sizes don't fit the data.
    pub fn cut(px: &[u8], width: u32, height: u32, stride: u32, area: &Area) -> Option<Gray> {
        let row = (width as usize).checked_mul(4)?;
        let (w, h, stride) = (width as usize, height as usize, stride as usize);
        if w == 0 || h == 0 || stride < row {
            return None;
        }
        if px.len() < stride.checked_mul(h - 1)?.checked_add(row)? {
            return None;
        }
        let at = |p: (f64, f64)| (p.0 * w as f64, p.1 * h as f64);
        let (o, r, d) = (at(area[0]), at(area[1]), at(area[3]));
        let across = (r.0 - o.0, r.1 - o.1);
        let down = (d.0 - o.0, d.1 - o.1);
        let (aw, ah) = (across.0.hypot(across.1), down.0.hypot(down.1));
        // NaN fails this too.
        if !(aw >= 16.0 && ah >= 16.0 && aw <= 1e5 && ah <= 1e5) {
            return None;
        }
        let step = (aw.max(ah) / SEARCH_SIDE).max(1.0);
        let (gw, gh) = ((aw / step) as usize, (ah / step) as usize);
        // Every output pixel is the mean of n by n points.
        let n = step.ceil() as usize;
        let (sx, sy) = ((gw * n) as f64, (gh * n) as f64);
        let mut data = Vec::with_capacity(gw * gh);
        for gy in 0..gh {
            for gx in 0..gw {
                let mut sum = 0u32;
                for j in 0..n {
                    let v = ((gy * n + j) as f64 + 0.5) / sy;
                    for i in 0..n {
                        let u = ((gx * n + i) as f64 + 0.5) / sx;
                        let x = (o.0 + across.0 * u + down.0 * v).max(0.0) as usize;
                        let y = (o.1 + across.1 * u + down.1 * v).max(0.0) as usize;
                        let p = &px[y.min(h - 1) * stride + x.min(w - 1) * 4..][..3];
                        sum += p[0] as u32 + 2 * p[1] as u32 + p[2] as u32;
                    }
                }
                data.push((sum / (4 * n * n) as u32) as u8);
            }
        }
        Some(Gray {
            width: gw,
            height: gh,
            data,
        })
    }

    /// Half the size.
    fn half(&self) -> Gray {
        let (w, h) = (self.width / 2, self.height / 2);
        let mut data = Vec::with_capacity(w * h);
        for y in 0..h {
            let (a, b) = (
                &self.data[2 * y * self.width..],
                &self.data[(2 * y + 1) * self.width..],
            );
            data.extend((0..w).map(|x| {
                let sum = [a[2 * x], a[2 * x + 1], b[2 * x], b[2 * x + 1]];
                (sum.iter().map(|&v| v as u32).sum::<u32>() / 4) as u8
            }));
        }
        Gray {
            width: w,
            height: h,
            data,
        }
    }

    /// What is darker than its surroundings, a square of `1/part` of the
    /// picture.
    fn dark(&self, part: usize) -> Option<BitMatrix> {
        let (w, h) = (self.width, self.height);
        let r = (w.min(h) / part / 2).max(3);
        // sums[y][x]: all pixels above and to the left.
        let mut sums = vec![0u64; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += self.data[y * w + x] as u64;
                sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
            }
        }
        let mut dark = BitMatrix::new(w as u32, h as u32).ok()?;
        for y in 0..h {
            let (t, b) = (y.saturating_sub(r), (y + r + 1).min(h));
            for x in 0..w {
                let (l, e) = (x.saturating_sub(r), (x + r + 1).min(w));
                let sum = sums[b * (w + 1) + e] + sums[t * (w + 1) + l]
                    - sums[t * (w + 1) + e]
                    - sums[b * (w + 1) + l];
                if (self.data[y * w + x] as u64) * (((b - t) * (e - l)) as u64) < sum {
                    dark.set(x as u32, y as u32);
                }
            }
        }
        Some(dark)
    }
}

/// A code in a frame, or in a part of one.
#[derive(Clone, PartialEq)]
pub struct Found {
    pub text: String,
    /// Its corners in what was searched (0..1).
    pub corners: [(f64, f64); 4],
}

impl fmt::Debug for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Found({} bytes)", self.text.len())
    }
}

/// The readable code nearest to the middle. `inverted` looks for light
/// codes on dark, which takes a search of its own.
pub fn find(gray: &Gray, inverted: bool) -> Option<Found> {
    let flip = if inverted { 0xff } else { 0 };
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(gray.width, gray.height, |x, y| {
        gray.data[y * gray.width + x] ^ flip
    });
    let (w, h) = (gray.width as f64, gray.height as f64);
    let off_center = |c: &[(f64, f64); 4]| {
        let x = c.iter().map(|p| p.0).sum::<f64>() / 4.0 - 0.5;
        let y = c.iter().map(|p| p.1).sum::<f64>() / 4.0 - 0.5;
        x * x + y * y
    };
    image
        .detect_grids()
        .into_iter()
        .filter_map(|grid| {
            let mut bytes = Vec::new();
            grid.decode_to(&mut bytes).ok()?;
            // Codes without a stated character set are UTF-8 today, and
            // Latin-1 by the old standard.
            let text = String::from_utf8(bytes)
                .unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
            (!text.is_empty()).then(|| Found {
                text,
                corners: grid.bounds.map(|p| (p.x as f64 / w, p.y as f64 / h)),
            })
        })
        .min_by(|a, b| off_center(&a.corners).total_cmp(&off_center(&b.corners)))
}

/// How codes that are drawn as pictures are looked for: at half the size
/// or not, and the part of the picture that light and dark are told apart
/// in. No single one finds them all; the order is by how many each adds.
const ART: [(bool, usize); 8] = [
    (false, 8),
    (true, 15),
    (true, 10),
    (true, 8),
    (false, 15),
    (true, 12),
    (false, 12),
    (false, 10),
];
/// How many of them are tried on one frame.
const ART_PER_FRAME: usize = 3;

/// A code whose modules are parts of a picture. ZXing's reader is far more
/// lenient with the three corner marks than `rqrr`.
fn find_art(gray: &Gray, part: usize) -> Option<Found> {
    let dark = gray.dark(part)?;
    let (w, h) = (gray.width as f64, gray.height as f64);
    let mut marks = detector::FindFinderPatterns(&dark, true, 1);
    detector::GenerateFinderPatternSets(&mut marks)
        .into_iter()
        .find_map(|set| {
            let code = detector::SampleQR(&dark, &set).ok()?;
            let read = decoder::Decode(code.getBits()).ok()?;
            let text = read.isValid().then(|| read.text())?;
            let p: [_; 4] = code.getPoints().get(..4)?.try_into().ok()?;
            (!text.is_empty()).then(|| Found {
                text,
                corners: p.map(|p| (p.x as f64 / w, p.y as f64 / h)),
            })
        })
}

/// Searches frame after frame, a little differently each time.
#[derive(Default)]
pub struct Searcher {
    inverted: bool,
    art: usize,
}

impl Searcher {
    /// The code in this cut-out of a frame, with its corners in the frame.
    pub fn search(&mut self, gray: &Gray, area: &Area) -> Option<Found> {
        // Damaged codes come from anywhere: a bug in reading one must not
        // take the camera down.
        let safe = |f: &dyn Fn() -> Option<Found>| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_default()
        };
        let mut found = safe(&|| find(gray, self.inverted));
        if found.is_none() {
            // Light on dark every other time, or as long as it works.
            self.inverted = !self.inverted;
            let half = gray.half();
            for _ in 0..ART_PER_FRAME {
                let (small, part) = ART[self.art];
                found = safe(&|| find_art(if small { &half } else { gray }, part));
                if found.is_some() {
                    break;
                }
                self.art = (self.art + 1) % ART.len();
            }
        }
        let mut found = found?;
        let [o, r, _, d] = *area;
        found.corners = found.corners.map(|(x, y)| {
            (
                o.0 + (r.0 - o.0) * x + (d.0 - o.0) * y,
                o.1 + (r.1 - o.1) * x + (d.1 - o.1) * y,
            )
        });
        Some(found)
    }
}

/// What a code asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    Link {
        /// As the browser will see it: lower case, punycode.
        host: String,
        url: String,
    },
    Wifi(Wifi),
    /// Anything else, other schemes included: shown, and can be copied.
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    Wep,
    /// WPA2 or WPA3 with a password.
    Wpa,
    /// WPA3 only.
    Sae,
}

impl Security {
    pub fn label(self) -> &'static str {
        match self {
            Security::Open => "Open network, not encrypted",
            Security::Wep => "WEP, an outdated encryption",
            Security::Wpa => "WPA, with a password",
            Security::Sae => "WPA3, with a password",
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Wifi {
    pub ssid: String,
    pub password: String,
    pub security: Security,
    pub hidden: bool,
}

impl fmt::Debug for Wifi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Wifi({:?})", self.security)
    }
}

pub fn classify(text: &str) -> Payload {
    let trimmed = text.trim();
    link(trimmed)
        .or_else(|| wifi(trimmed).map(Payload::Wifi))
        .unwrap_or_else(|| Payload::Text(text.to_string()))
}

fn link(text: &str) -> Option<Payload> {
    // The scheme in full: "http:host" is a link to a lenient parser, not
    // to people.
    let has = |s: &str| {
        text.get(..s.len())
            .is_some_and(|t| t.eq_ignore_ascii_case(s))
    };
    if !has("http://") && !has("https://") {
        return None;
    }
    // A parser drops tabs and line breaks silently; no honest link has them.
    if text.chars().any(|c| c.is_whitespace() || is_unseen(c)) {
        return None;
    }
    let mut url = url::Url::parse(text).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    // "https://bank.com@evil.org": a name in front of the host is no use on
    // a phone but to deceive.
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    let host = url.host_str().filter(|h| !h.is_empty())?.to_string();
    Some(Payload::Link {
        host,
        url: url.into(),
    })
}

/// `WIFI:T:WPA;S:name;P:password;H:true;;`, fields in any order, with `\`
/// before `\ ; , : "`.
fn wifi(text: &str) -> Option<Wifi> {
    if !text.get(..5)?.eq_ignore_ascii_case("WIFI:") {
        return None;
    }
    let (mut ssid, mut password, mut kind, mut hidden) = (None, String::new(), None, false);
    let mut field = String::new();
    let mut key: Option<String> = None;
    let mut chars = text[5..].chars();
    loop {
        match chars.next() {
            Some('\\') => field.extend(chars.next()),
            Some(':') if key.is_none() => key = Some(std::mem::take(&mut field)),
            c @ (Some(';') | None) => {
                let value = std::mem::take(&mut field);
                match key.take().map(|k| k.to_ascii_uppercase()).as_deref() {
                    Some("S") => ssid = Some(value),
                    Some("P") => password = value,
                    Some("T") => kind = Some(value.to_ascii_uppercase()),
                    Some("H") => hidden = value.eq_ignore_ascii_case("true"),
                    _ => {}
                }
                if c.is_none() {
                    break;
                }
            }
            Some(c) => field.push(c),
        }
    }
    let ssid = ssid.filter(|s| !s.is_empty() && s.len() <= 32)?;
    let security = match kind.as_deref().unwrap_or("") {
        "" | "NOPASS" if password.is_empty() => Security::Open,
        "NOPASS" => Security::Open,
        "WEP" => Security::Wep,
        "" | "WPA" | "WPA2" | "WPA3" | "WPA/WPA2" | "WPA2/WPA3" => Security::Wpa,
        "SAE" => Security::Sae,
        // Company networks (EAP) need more than a code holds.
        _ => return None,
    };
    let fits = match security {
        Security::Open => true,
        Security::Wep | Security::Sae => !password.is_empty(),
        Security::Wpa => (8..=64).contains(&password.len()),
    };
    if !fits || password.contains(['\0', '\n', '\r']) {
        return None;
    }
    if security == Security::Open {
        password.clear();
    }
    Some(Wifi {
        ssid,
        password,
        security,
        hidden,
    })
}

/// Characters that show nothing or reorder what is around them.
fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

/// Text to show: at most `max` characters, line breaks kept, and what the
/// eye can't see written out.
pub fn visible(text: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i == max {
            out.push('…');
            break;
        }
        if c == '\n' {
            out.push(c);
        } else if is_unseen(c) {
            out.push_str(&format!("⟨{:04X}⟩", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// Holds on to the code in view, so that it doesn't flicker when single
/// frames can't be read.
#[derive(Default)]
pub struct Tracker {
    current: Option<(Found, Instant)>,
}

impl Tracker {
    /// The result of one search. True when the code to show changed: a new
    /// one, another one, or none any more.
    pub fn update(&mut self, found: Option<Found>, now: Instant) -> bool {
        match (found, &mut self.current) {
            (Some(f), Some((cur, seen))) if f.text == cur.text => {
                *cur = f;
                *seen = now;
                false
            }
            (Some(f), cur) => {
                *cur = Some((f, now));
                true
            }
            (None, Some((_, seen))) if now.duration_since(*seen) >= FORGET_AFTER => {
                self.current = None;
                true
            }
            (None, _) => false,
        }
    }

    pub fn current(&self) -> Option<&Found> {
        self.current.as_ref().map(|(f, _)| f)
    }

    /// Whether the code was in view just now (for its outline).
    pub fn in_view(&self, now: Instant) -> bool {
        self.current
            .as_ref()
            .is_some_and(|(_, seen)| now.duration_since(*seen) < Duration::from_millis(600))
    }

    pub fn clear(&mut self) -> bool {
        self.current.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A photo of a code: `size` pixels wide, turned by `angle` degrees,
    /// leaning back by `lean`, blurred, on uneven light, with noise.
    struct Photo {
        size: f64,
        angle: f64,
        lean: f64,
        blur: usize,
        contrast: f64,
        inverted: bool,
        at: (f64, f64),
    }

    impl Default for Photo {
        fn default() -> Self {
            Photo {
                size: 700.0,
                angle: 0.0,
                lean: 0.0,
                blur: 0,
                contrast: 1.0,
                inverted: false,
                at: (0.5, 0.5),
            }
        }
    }

    const W: usize = 2008;
    const H: usize = 1512;

    fn paint(frame: &mut [u8], text: &str, p: &Photo) {
        let code = qrcode::QrCode::new(text).unwrap();
        let n = code.width() as i64;
        let modules = code.to_colors();
        let (sin, cos) = p.angle.to_radians().sin_cos();
        let mut seed = 7u32;
        for y in 0..H {
            for x in 0..W {
                let (dx, dy) = (x as f64 - p.at.0 * W as f64, y as f64 - p.at.1 * H as f64);
                let d = 1.0 + p.lean * dy / H as f64;
                let (dx, dy) = (dx / d, dy / d);
                let u = (dx * cos + dy * sin) / p.size + 0.5;
                let v = (-dx * sin + dy * cos) / p.size + 0.5;
                let (mx, my) = ((u * n as f64).floor(), (v * n as f64).floor());
                let (mx, my) = (mx as i64, my as i64);
                if mx < -4 || my < -4 || mx >= n + 4 || my >= n + 4 {
                    continue;
                }
                let inside = mx >= 0 && my >= 0 && mx < n && my < n;
                let dark = inside && modules[(my * n + mx) as usize] == qrcode::Color::Dark;
                let light = 0.55 + 0.4 * x as f64 / W as f64;
                let v = 0.5 + p.contrast * if dark != p.inverted { -0.42 } else { 0.42 };
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 24) as f64 / 255.0 * 16.0 - 8.0;
                let v = (v * light * 255.0 + noise).clamp(0.0, 255.0) as u8;
                frame[(y * W + x) * 4..][..3].fill(v);
            }
        }
        for _ in 0..2 {
            for (step, len) in [(4, W), (W * 4, H)] {
                if p.blur == 0 {
                    continue;
                }
                let lines = if step == 4 { H } else { W };
                for l in 0..lines {
                    let base = if step == 4 { l * W * 4 } else { l * 4 };
                    let line: Vec<u32> = (0..len).map(|i| frame[base + i * step] as u32).collect();
                    for i in 0..len {
                        let (a, b) = (i.saturating_sub(p.blur), (i + p.blur + 1).min(len));
                        let v = line[a..b].iter().sum::<u32>() / (b - a) as u32;
                        frame[base + i * step..][..3].fill(v as u8);
                    }
                }
            }
        }
    }

    /// The middle square of the frame.
    const MIDDLE: Area = {
        let a = (W - H) as f64 / 2.0 / W as f64;
        [(a, 0.0), (1.0 - a, 0.0), (1.0 - a, 1.0), (a, 1.0)]
    };

    fn cut(frame: &[u8], area: &Area) -> Gray {
        Gray::cut(frame, W as u32, H as u32, W as u32 * 4, area).unwrap()
    }

    fn photo(text: &str, p: Photo) -> Gray {
        let mut frame = vec![110u8; W * H * 4];
        paint(&mut frame, text, &p);
        cut(&frame, &MIDDLE)
    }

    const LINK: &str = "https://example.org/menu?table=12";

    #[test]
    fn reads_codes_as_phones_see_them() {
        let d = Photo::default;
        let photos = [
            ("straight", d()),
            ("small", Photo { size: 260.0, ..d() }),
            ("turned", Photo { angle: 33.0, ..d() }),
            (
                "upside down",
                Photo {
                    angle: 180.0,
                    ..d()
                },
            ),
            (
                "leaning",
                Photo {
                    angle: 12.0,
                    lean: 0.5,
                    ..d()
                },
            ),
            ("out of focus", Photo { blur: 7, ..d() }),
            (
                "faint",
                Photo {
                    contrast: 0.35,
                    ..d()
                },
            ),
        ];
        for (name, p) in photos {
            let found = find(&photo(LINK, p), false);
            assert_eq!(found.map(|f| f.text).as_deref(), Some(LINK), "{name}");
        }
        let light_on_dark = photo(
            LINK,
            Photo {
                inverted: true,
                ..d()
            },
        );
        assert_eq!(find(&light_on_dark, true).unwrap().text, LINK);
    }

    #[test]
    fn corners_and_the_code_in_the_middle() {
        let mut frame = vec![110u8; W * H * 4];
        let near = Photo {
            size: 400.0,
            at: (0.45, 0.5),
            ..Photo::default()
        };
        let far = Photo {
            size: 400.0,
            at: (0.72, 0.2),
            ..Photo::default()
        };
        paint(&mut frame, "far", &far);
        paint(&mut frame, "near", &near);
        // The library estimates one corner, off by up to a module.
        let half = (200.0 / W as f64, 200.0 / H as f64);
        // The corners are the frame's, however the phone is held.
        for turn in 0..4 {
            let mut area = MIDDLE;
            area.rotate_left(turn);
            let found = Searcher::default()
                .search(&cut(&frame, &area), &area)
                .unwrap();
            assert_eq!(found.text, "near");
            for (x, y) in found.corners {
                assert!(((x - 0.45).abs() - half.0).abs() < 0.02, "{turn}: {x}");
                assert!(((y - 0.5).abs() - half.1).abs() < 0.02, "{turn}: {y}");
            }
        }
    }

    /// A code made of a painting (Stable Diffusion with a ControlNet), as
    /// the sideways sensor sees it. Upright only, and not in every frame.
    #[test]
    fn a_code_hidden_in_a_picture() {
        const SIDE: usize = 384;
        let art = include_bytes!("../testdata/art-code.gray");
        let mut frame = vec![110u8; W * H * 4];
        let size = 1100;
        for y in 0..size {
            for x in 0..size {
                // Turned a quarter: the picture's top is at the left.
                let (u, v) = (size - 1 - y, x);
                let p = art[v * SIDE / size * SIDE + u * SIDE / size];
                let (fx, fy) = (x + (W - size) / 2, y + (H - size) / 2);
                frame[(fy * W + fx) * 4..][..3].fill(p);
            }
        }
        let mut area = MIDDLE;
        area.rotate_right(1);
        let gray = cut(&frame, &area);
        let mut searcher = Searcher::default();
        let found = (0..4).find_map(|_| searcher.search(&gray, &area)).unwrap();
        assert_eq!(found.text, "YOUR STRING");
        let x = found.corners.iter().map(|c| c.0).sum::<f64>() / 4.0;
        let y = found.corners.iter().map(|c| c.1).sum::<f64>() / 4.0;
        assert!((x - 0.5).abs() < 0.1 && (y - 0.5).abs() < 0.1, "{x} {y}");
        // Once found, found at once.
        assert!(searcher.search(&gray, &area).is_some());
    }

    #[test]
    fn frames_that_make_no_sense() {
        let px = vec![0u8; 64 * 64 * 4];
        let all: Area = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        assert!(Gray::cut(&px, 64, 64, 256, &all).is_some());
        for (w, h, s) in [
            (0, 64, 256),
            (64, 0, 256),
            (64, 64, 255),
            (64, 65, 256),
            (u32::MAX, u32::MAX, u32::MAX),
        ] {
            assert!(Gray::cut(&px, w, h, s, &all).is_none(), "{w}x{h}/{s}");
        }
        for bad in [f64::NAN, f64::INFINITY, 0.0] {
            assert!(Gray::cut(&px, 64, 64, 256, &[(bad, bad); 4]).is_none());
        }
        // Past the edges is the edge.
        let wide: Area = [(-1.0, -1.0), (2.0, -1.0), (2.0, 2.0), (-1.0, 2.0)];
        let blank = Gray::cut(&px, 64, 64, 256, &wide).unwrap();
        for _ in 0..4 {
            assert_eq!(Searcher::default().search(&blank, &wide), None);
        }
    }

    fn host_of(text: &str) -> Option<String> {
        match classify(text) {
            Payload::Link { host, url } => {
                // What is shown is what opens.
                assert_eq!(
                    url::Url::parse(&url).unwrap().host_str(),
                    Some(host.as_str())
                );
                assert!(url.is_ascii(), "{url}");
                Some(host)
            }
            _ => None,
        }
    }

    #[test]
    fn a_link_shows_the_host_it_goes_to() {
        for (text, host) in [
            ("https://example.org/a", "example.org"),
            ("HTTPS://EXAMPLE.ORG/A", "example.org"),
            (" http://192.168.1.1:8080/ ", "192.168.1.1"),
            ("https://bank.com@evil.org/login", "evil.org"),
            ("https://bank.com:pw@evil.org", "evil.org"),
            ("https://bank.com%2f@evil.org", "evil.org"),
            ("https://evil.org\\@bank.com", "evil.org"),
            ("https://evil.org#@bank.com", "evil.org"),
            // Cyrillic letters that look like Latin ones.
            ("https://\u{430}pple.com", "xn--pple-43d.com"),
            ("https://0x7f.1/", "127.0.0.1"),
            ("http:///x", "x"),
        ] {
            assert_eq!(host_of(text).as_deref(), Some(host), "{text}");
        }
        assert!(matches!(classify("https://bank.com:pw@evil.org/x"),
            Payload::Link { url, .. } if url == "https://evil.org/x"));
    }

    #[test]
    fn nothing_else_opens() {
        for text in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "tel:+491234",
            "intent://x#Intent;end",
            "data:text/html,x",
            "ftp://example.org",
            "http:example.org",
            "https://",
            "example.org",
            "--help",
            "https://exam\u{202e}ple.org",
            "https://a.org/\u{200b}",
            "https://a.org/ b",
            "https://a.org/\nhttps://b.org",
            "https://a.org/\0",
            "",
            "h\u{e9}",
        ] {
            assert_eq!(classify(text), Payload::Text(text.into()), "{text:?}");
        }
    }

    #[test]
    fn wifi_codes() {
        let w = |t: &str| match classify(t) {
            Payload::Wifi(w) => Some((w.ssid, w.password, w.security, w.hidden)),
            _ => None,
        };
        let s = String::from;
        assert_eq!(
            w("WIFI:T:WPA;S:Home;P:secret123;;"),
            Some((s("Home"), s("secret123"), Security::Wpa, false))
        );
        assert_eq!(
            w("wifi:p:secret123;h:true;s:Home"),
            Some((s("Home"), s("secret123"), Security::Wpa, true))
        );
        assert_eq!(
            w(r#"WIFI:S:a\;b\:c\\;T:WPA;P:p\,\"w:x 9;;"#),
            Some((s(r"a;b:c\"), s("p,\"w:x 9"), Security::Wpa, false))
        );
        assert_eq!(
            w("WIFI:S:Cafe;;"),
            Some((s("Cafe"), s(""), Security::Open, false))
        );
        assert_eq!(
            w("WIFI:S:Cafe;T:nopass;P:x;;"),
            Some((s("Cafe"), s(""), Security::Open, false))
        );
        assert_eq!(w("WIFI:S:New;T:SAE;P:pw;;").unwrap().2, Security::Sae);
        for bad in [
            "WIFI:",
            "WIFI:;;;;",
            "WIFI:T:WPA;P:secret123;;",
            "WIFI:S:;P:secret123;;",
            "WIFI:S:x;T:WPA;P:short;;",
            "WIFI:S:x;T:WPA2-EAP;P:secret123;;",
            "WIFI:S:x;T:WPA;P:secret\n123;;",
            "WIFI:S:x\\",
            "WIF",
            "WIFI:S:0123456789012345678901234567890123;P:secret123;;",
            "WIFI\u{e9}:",
        ] {
            assert!(!matches!(w(bad), Some((_, _, Security::Wpa, _))), "{bad:?}");
        }
    }

    #[test]
    fn logs_say_nothing() {
        let code = classify("WIFI:T:WPA;S:Home;P:secret123;;");
        assert!(!format!("{code:?}").contains("secret"));
        let found = Found {
            text: "secret".into(),
            corners: [(0.0, 0.0); 4],
        };
        assert!(!format!("{found:?}").contains("secret"));
    }

    #[test]
    fn unseen_characters_are_shown() {
        assert_eq!(visible("a\u{202e}b\tc\nd", 99), "a⟨202E⟩b⟨0009⟩c\nd");
        assert_eq!(visible("abcdef", 3), "abc…");
        assert_eq!(visible("äöü", 3), "äöü");
    }

    #[test]
    fn a_code_stays_for_a_moment() {
        let f = |t: &str| {
            Some(Found {
                text: t.into(),
                corners: [(0.0, 0.0); 4],
            })
        };
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut t = Tracker::default();
        assert!(!t.update(None, t0));
        assert!(t.update(f("a"), t0));
        assert!(!t.update(f("a"), at(200)));
        assert!(!t.update(None, at(2600)));
        assert!(!t.in_view(at(2600)));
        assert!(t.current().is_some());
        assert!(t.update(None, at(2700)));
        assert!(t.current().is_none());
        assert!(t.update(f("a"), at(3000)));
        assert!(t.update(f("b"), at(3100)));
        assert!(t.clear() && !t.clear());
    }
}
