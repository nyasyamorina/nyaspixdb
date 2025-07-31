use crate::database::{Database, JsonObject};


pub struct BrightnessChecker {
    average: Option<AverageBrightness>,
    proportion: Option<ProportionBrightness>,
}
impl BrightnessChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        if let Some(comma_idx) = arg.find(',') {
            let (f, l) = arg.split_at(comma_idx);
            let mut this = Self { average: None, proportion: None };
            match AverageOrProportion::parse(f)? {
                AverageOrProportion::Average(a) => this.average = Some(a),
                AverageOrProportion::Proportion(p) => this.proportion = Some(p),
            }
            let l = unsafe { str::from_utf8_unchecked(&l.as_bytes()[1..]) }; // drop the starting comma
            match AverageOrProportion::parse(l)? {
                AverageOrProportion::Average(a) => {
                    if this.average.is_some() {
                        return None;
                    }
                    this.average = Some(a);
                },
                AverageOrProportion::Proportion(p) => {
                    if this.proportion.is_some() {
                        return None;
                    }
                    this.proportion = Some(p);
                },
            }
            Some(this)
        } else {
            match AverageOrProportion::parse(arg)? {
                AverageOrProportion::Average(a) => Some(BrightnessChecker { average: Some(a), proportion: None }),
                AverageOrProportion::Proportion(p) => Some(BrightnessChecker { average: None, proportion: Some(p) }),
            }
        }
    }

    pub fn empty() -> Self {
        Self { average: None, proportion: None }
    }

    fn check(&self, b: &[u64; 100]) -> bool {
        if let Some(ref a) = self.average {
            if !a.check(b) {
                return false;
            }
        }
        if let Some(ref p) = self.proportion {
            if !p.check(b) {
                return false;
            }
        }
        true
    }
}

struct AverageBrightness {
    comp: Comparesion,
    threshold: usize,
}
impl AverageBrightness {
    fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.as_bytes().iter();
        let comp = Comparesion::parse(*iter.next()?)?;
        let threshold = str::from_utf8(iter.as_slice()).ok().and_then(|s| s.parse().ok())?;
        if threshold > 100 {
            return None;
        }
        Some(Self { comp, threshold })
    }

    fn check(&self, b: &[u64; 100]) -> bool {
        let darker = sum(&b[0..self.threshold]);
        let exact = b.get(self.threshold).unwrap_or(&0);
        let brighter = sum(&b[self.threshold + 1 .. 100]);
        match self.comp {
            Comparesion::Bigger => *exact + brighter >= darker,
            Comparesion::Smaller => *exact + darker >= brighter,
        }
    }
}

struct ProportionBrightness {
    comp: Comparesion,
    threshold: usize,
    proportion: u64,
}
impl ProportionBrightness {
    fn check(&self, b: &[u64; 100]) -> bool {
        let darker = sum(&b[0..self.threshold]);
        let exact = b.get(self.threshold).unwrap_or(&0);
        let brighter = sum(&b[self.threshold + 1 .. 100]);
        let (p, n) = match self.comp {
            Comparesion::Bigger => (brighter, darker),
            Comparesion::Smaller => (darker, brighter),
        };
        (100 - self.proportion) * (p + *exact) >= self.proportion * n
    }
}

enum AverageOrProportion {
    Average(AverageBrightness),
    Proportion(ProportionBrightness),
}
impl AverageOrProportion {
    fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.split(';');
        let a = AverageBrightness::parse(iter.next()?)?;
        if let Some(p) = iter.next() {
            if iter.next().is_some() {
                return None;
            }
            let proportion = p.parse().ok()?;
            if proportion > 100 {
                return None;
            }
            Some(AverageOrProportion::Proportion(ProportionBrightness {
                comp: a.comp, threshold: a.threshold, proportion,
            }))
        } else {
            Some(AverageOrProportion::Average(a))
        }
    }
}

pub struct DimensionChecker {
    width: Option<SizeChecker>,
    height: Option<SizeChecker>,
}
impl DimensionChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.split(',');
        let width_arg = iter.next()?;
        let width = if width_arg.is_empty() {
            None
        } else {
            Some(SizeChecker::parse(width_arg)?)
        };
        let height_arg = iter.next()?;
        let height = if height_arg.is_empty() {
            None
        } else {
            Some(SizeChecker::parse(height_arg)?)
        };
        if iter.next().is_some() {
            return None;
        }
        Some(Self { width, height })
    }

    pub fn empty() -> Self {
        Self { width: None, height: None }
    }

    fn is_unpassable(&self) -> bool {
        if let Some(w) = self.width.as_ref() {
            if w.is_unpassable() {
                return true;
            }
        }
        if let Some(h) = self.height.as_ref() {
            if h.is_unpassable() {
                return true;
            }
        }
        false
    }

    fn check(&self, width: u32, height: u32) -> bool {
        if let Some(ref w) = self.width {
            if !w.check(width) {
                return false;
            }
        }
        if let Some(ref h) = self.height {
            if !h.check(height) {
                return false;
            }
        }
        true
    }
}

struct SizeChecker {
    comp: Comparesion,
    threshold: u32,
}
impl SizeChecker {
    fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.as_bytes().iter();
        let comp = Comparesion::parse(*iter.next()?)?;
        let threshold = str::from_utf8(iter.as_slice()).ok().and_then(|s| s.parse().ok())?;
        Some(Self { comp, threshold })
    }

    fn is_unpassable(&self) -> bool {
        match self.comp {
            Comparesion::Bigger => self.threshold == u32::MAX,
            Comparesion::Smaller => self.threshold == u32::MIN,
        }
    }

    fn check(&self, size: u32) -> bool {
        match self.comp {
            Comparesion::Bigger => size >= self.threshold,
            Comparesion::Smaller => size <= self.threshold,
        }
    }
}

pub struct AspectRatioChecker {
    lower: Option<Ratio>,
    upper: Option<Ratio>,
}
impl AspectRatioChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.split("..");
        let lower_arg = iter.next()?;
        let lower = if lower_arg.is_empty() {
            None
        } else {
            Some(Ratio::parse(lower_arg)?)
        };
        let upper_arg = iter.next()?;
        let upper = if upper_arg.is_empty() {
            None
        } else {
            Some(Ratio::parse(upper_arg)?)
        };
        if iter.next().is_some() {
            return None;
        }
        Some(Self { lower, upper })
    }

    pub fn empty() -> Self {
        Self { lower: None, upper: None }
    }

    fn is_unpassable(&self) -> bool {
        if let Some(l) = self.lower.as_ref() {
            if let Some(u) = self.upper.as_ref() {
                return u.is_less_than(l);
            }
        }
        false
    }

    fn check(&self, r: &Ratio) -> bool {
        if let Some(l) = self.lower.as_ref() {
            if !l.is_less_than_or_equal_to(r) {
                return false;
            }
        }
        if let Some(u) = self.upper.as_ref() {
            if !r.is_less_than_or_equal_to(u) {
                return false;
            }
        }
        true
    }
}

struct Ratio {
    w: u32,
    h: u32,
}
impl Ratio {
    fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.split(':');
        let w = iter.next()?.parse().ok()?;
        let h = iter.next()?.parse().ok()?;
        if iter.next().is_some() {
            return None;
        }
        let d = gcd(w, h);
        Some(Self { w: w / d, h: h / d })
    }

    fn is_less_than(&self, other: &Ratio) -> bool {
        (self.w as u64 * other.h as u64) < (self.h as u64 * other.w as u64)
    }

    fn is_less_than_or_equal_to(&self, other: &Ratio) -> bool {
        (self.w as u64 * other.h as u64) <= (self.h as u64 * other.w as u64)
    }
}

enum Comparesion {
    Bigger,
    Smaller,
}
impl Comparesion {
    fn parse(c: u8) -> Option<Self> {
        match c {
            b'>' => Some(Self::Bigger),
            b'<' => Some(Self::Smaller),
            _ => None,
        }
    }
}

pub struct ImageInfoChecker {
    bright_info: Box<[u64; 100]>,
    bright: BrightnessChecker,
    dimension: DimensionChecker,
    aspect_ratio: AspectRatioChecker,
}
impl ImageInfoChecker {
    pub fn new(bright: BrightnessChecker, dimension: DimensionChecker, aspect_ratio: AspectRatioChecker) -> Self {
        Self {
            bright_info: unsafe { Box::new_uninit().assume_init() },
            bright,
            dimension,
            aspect_ratio,
        }
    }

    pub fn is_unpassable(&self) -> bool {
        self.dimension.is_unpassable() || self.aspect_ratio.is_unpassable()
    }

    pub fn check(&mut self, pid: &str, img_info: &JsonObject) -> bool {
        let mut has_dimension = true;
        let width = match img_info.get(Database::IMAGE_INFOMATION_WIDTH_KEY).and_then(|v| v.as_u64()) {
            None => {
                warn!(
                    "{}, except unsigned integer for \"{}/{}/<array index>/{}\"",
                    Database::INVALID_FORMAT,
                    Database::IMAGE_INFOMATIONS_KEY,
                    pid,
                    Database::IMAGE_INFOMATION_WIDTH_KEY,
                );
                has_dimension = false;
                None
            },
            Some(w) => Some(w),
        };
        let height = match img_info.get(Database::IMAGE_INFOMATION_HEIGHT_KEY).and_then(|v| v.as_u64()) {
            None => {
                warn!(
                    "{}, except unsigned integer for \"{}/{}/<array index>/{}\"",
                    Database::INVALID_FORMAT,
                    Database::IMAGE_INFOMATIONS_KEY,
                    pid,
                    Database::IMAGE_INFOMATION_HEIGHT_KEY,
                );
                has_dimension = false;
                None
            },
            Some(h) => Some(h),
        };

        if has_dimension {
            let width = width.unwrap() as u32;
            let height = height.unwrap() as u32;
            if !self.dimension.check(width, height) {
                return false;
            }
            if !self.aspect_ratio.check(&Ratio { w: width, h: height }) {
                return false;
            }
        }
        self.check_brightness(pid, img_info)
    }

    fn check_brightness(&mut self, pid: &str, img_info: &JsonObject) -> bool {
        let mut has_correct_format = false;
        let mut result = true;

        if let Some(f) = img_info.get(Database::IMAGE_INFOMATION_IMAGE_FORMAT_KEY).and_then(|v| v.as_str()) {
            if f.eq(image::ImageFormat::Gif.extensions_str()[0]) {
                return true;
            }
        } else {
            warn!(
                "{}, except string for \"{}/{}/<array index>/{}\"",
                Database::INVALID_FORMAT,
                Database::IMAGE_INFOMATIONS_KEY,
                pid,
                Database::IMAGE_INFOMATION_IMAGE_FORMAT_KEY,
            );
        }

        if let Some(b) = img_info.get(Database::IMAGE_INFOMATION_BRIGHTNESS_KEY).and_then(|v| v.as_array()) {
            has_correct_format = true;
            let mut index = 0;
            while index < 100 {
                if let Some(bb) = b.get(index) {
                    if let Some(bb) = bb.as_number().and_then(|n| n.as_u64()) {
                        self.bright_info[index] = bb;
                    } else {
                        has_correct_format = false;
                        self.bright_info[index] = 0;
                    }
                    index += 1;
                } else {
                    has_correct_format = false;
                    break;
                }
            }
            self.bright_info[index..100].fill(0);

            result = self.bright.check(&self.bright_info);
        }

        if !has_correct_format {
            warn!(
                "{}, except array cantains 100 not-negative integers for \"{}/{}/<array index>/{}\"",
                Database::INVALID_FORMAT,
                Database::IMAGE_INFOMATIONS_KEY,
                pid,
                Database::IMAGE_INFOMATION_BRIGHTNESS_KEY,
            );
        }
        result
    }
}


fn sum(b: &[u64]) -> u64 {
    let mut total = 0;
    for bb in b {
        total += *bb;
    }
    total
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b > 0 {
        (a, b) = (b, a % b)
    }
    a
}
