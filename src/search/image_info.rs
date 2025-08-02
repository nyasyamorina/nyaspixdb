use crate::{
    database::{
        Database,
        JsonObject,
    },
    search::common::{
        Comparesion,
        ThresholdChecker,
    }
};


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
                AverageOrProportion::Average(a) =>
                    Some(BrightnessChecker { average: Some(a), proportion: None }),
                AverageOrProportion::Proportion(p) =>
                    Some(BrightnessChecker { average: None, proportion: Some(p) }),
            }
        }
    }

    pub fn empty() -> Self {
        Self { average: None, proportion: None }
    }

    fn reduce(&mut self) -> bool {
        if let Some(a) = self.average.as_ref() {
            if a.is_empty() {
                self.average = None;
            }
        }
        if let Some(p) = self.proportion.as_ref() {
            if p.is_empty() {
                self.proportion = None;
            }
        }
        self.average.is_some() || self.proportion.is_some()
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
impl Default for BrightnessChecker {
    fn default() -> Self {
        Self::empty()
    }
}

struct AverageBrightness {
    checker: ThresholdChecker,
}
impl AverageBrightness {
    fn parse(arg: &str) -> Option<Self> {
        let checker = ThresholdChecker::parse(arg)?;
        if checker.threshold > 100 {
            return None;
        }
        Some(Self { checker })
    }

    fn is_empty(&self) -> bool {
        self.checker.is_empty()
    }

    fn check(&self, b: &[u64; 100]) -> bool {
        let t = self.checker.threshold as usize;
        let darker = sum(&b[0..t]);
        let exact = b.get(t).unwrap_or(&0);
        let brighter = sum(&b[t + 1 .. 100]);
        match self.checker.comp {
            Comparesion::Bigger => *exact + brighter >= darker,
            Comparesion::Smaller => *exact + darker >= brighter,
        }
    }
}

struct ProportionBrightness {
    checker: ThresholdChecker,
    proportion: u8,
}
impl ProportionBrightness {
    fn is_empty(&self) -> bool {
        if self.proportion < 100 {
            return false;
        }
        match self.checker.comp {
            Comparesion::Bigger => self.checker.threshold == 0,
            Comparesion::Smaller => self.checker.threshold >= 100,
        }
    }

    fn check(&self, b: &[u64; 100]) -> bool {
        let t = self.checker.threshold as usize;
        let darker = sum(&b[0..t]);
        let exact = b.get(t).unwrap_or(&0);
        let brighter = sum(&b[t + 1 .. 100]);
        let (p, n) = match self.checker.comp {
            Comparesion::Bigger => (brighter, darker),
            Comparesion::Smaller => (darker, brighter),
        };
        let pp = self.proportion as u64;
        (100 - pp) * (p + *exact) >= pp * n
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
                checker: a.checker, proportion,
            }))
        } else {
            Some(AverageOrProportion::Average(a))
        }
    }
}

pub struct DimensionChecker {
    width: Option<ThresholdChecker>,
    height: Option<ThresholdChecker>,
}
impl DimensionChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.split(',');
        let width_arg = iter.next()?;
        let width = if width_arg.is_empty() {
            None
        } else {
            Some(ThresholdChecker::parse(width_arg)?)
        };
        let height_arg = iter.next()?;
        let height = if height_arg.is_empty() {
            None
        } else {
            Some(ThresholdChecker::parse(height_arg)?)
        };
        if iter.next().is_some() {
            return None;
        }
        Some(Self { width, height })
    }

    pub fn empty() -> Self {
        Self { width: None, height: None }
    }

    fn reduce(&mut self) -> bool {
        if let Some(w) = self.width.as_ref() {
            if w.is_empty() {
                self.width = None;
            }
        }
        if let Some(h) = self.height.as_ref() {
            if h.is_empty() {
                self.height = None;
            }
        }
        self.width.is_some() || self.height.is_some()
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
impl Default for DimensionChecker {
    fn default() -> Self {
        Self::empty()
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

    pub fn reduce(&mut self) -> bool {
        if let Some(l) = self.lower.as_ref() {
            if l.w == 0 {
                self.lower = None;
            }
        }
        if let Some(u) = self.upper.as_ref() {
            if u.h == 0 {
                self.upper = None;
            }
        }
        self.lower.is_some() || self.upper.is_some()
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
impl Default for AspectRatioChecker {
    fn default() -> Self {
        Self::empty()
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


pub struct ImageInfoChecker {
    missing_key_default: bool,
    bright_info: Box<[u64; 100]>,
    bright: Option<BrightnessChecker>,
    dimension: Option<DimensionChecker>,
    aspect_ratio: Option<AspectRatioChecker>,
}
impl ImageInfoChecker {
    pub fn new(
        missing_key_default: bool,
        mut bright: BrightnessChecker,
        mut dimension: DimensionChecker,
        mut aspect_ratio: AspectRatioChecker,
    ) -> Self {
        let b = bright.reduce();
        let d = dimension.reduce();
        let a = aspect_ratio.reduce();
        Self {
            missing_key_default,
            bright_info: unsafe { Box::new_uninit().assume_init() },
            bright: if b { Some(bright) } else { None },
            dimension: if d { Some(dimension) } else { None },
            aspect_ratio: if a { Some(aspect_ratio) } else { None },
        }
    }

    pub fn is_unpassable(&self) -> bool {
        if let Some(d) = self.dimension.as_ref() {
            if d.is_unpassable() {
                return true;
            }
        }
        if let Some(a) = self.aspect_ratio.as_ref() {
            if a.is_unpassable() {
                return true;
            }
        }
        false
    }

    pub fn is_empty(&self) -> bool {
        self.bright.is_none() && self.dimension.is_none() && self.aspect_ratio.is_none()
    }

    pub fn check(&mut self, pid: &str, idx: usize, img_info: &JsonObject) -> bool {
        self.check_dimension(pid, idx, img_info) && self.check_brightness(pid, idx, img_info)
    }

    fn check_dimension(&self, pid: &str, idx: usize, img_info: &JsonObject) -> bool {
        if self.dimension.is_none() && self.aspect_ratio.is_none() {
            return true;
        }

        let mut has_dimension = true;
        let width = match img_info.get(Database::IMAGE_INFORMATION_WIDTH_KEY).and_then(|v| v.as_u64()) {
            None => {
                warn!(
                    "{}, except unsigned integer for \"{}/{}/[{}]/{}\"",
                    Database::INVALID_FORMAT,
                    Database::IMAGE_INFORMATIONS_KEY,
                    pid,
                    idx,
                    Database::IMAGE_INFORMATION_WIDTH_KEY,
                );
                has_dimension = false;
                None
            },
            Some(w) => Some(w),
        };
        let height = match img_info.get(Database::IMAGE_INFORMATION_HEIGHT_KEY).and_then(|v| v.as_u64()) {
            None => {
                warn!(
                    "{}, except unsigned integer for \"{}/{}/[{}]/{}\"",
                    Database::INVALID_FORMAT,
                    Database::IMAGE_INFORMATIONS_KEY,
                    pid,
                    idx,
                    Database::IMAGE_INFORMATION_HEIGHT_KEY,
                );
                has_dimension = false;
                None
            },
            Some(h) => Some(h),
        };

        if has_dimension {
            let width = width.unwrap() as u32;
            let height = height.unwrap() as u32;
            if let Some(d) = self.dimension.as_ref() {
                if !d.check(width, height) {
                    return false;
                }
            }
            if let Some(a) = self.aspect_ratio.as_ref() {
                if !a.check(&Ratio { w: width, h: height }) {
                    return false;
                }
            }
            true
        } else {
            self.missing_key_default
        }
    }

    fn check_brightness(&mut self, pid: &str, idx: usize, img_info: &JsonObject) -> bool {
        let bright = match self.bright.as_ref() {
            Some(b) => b,
            None => return true,
        };

        let mut has_correct_format = false;
        let mut result = true;

        if let Some(f) = img_info.get(Database::IMAGE_INFORMATION_IMAGE_FORMAT_KEY).and_then(|v| v.as_str()) {
            if f.eq(image::ImageFormat::Gif.extensions_str()[0]) {
                return self.missing_key_default;
            }
        } else {
            warn!(
                "{}, except string for \"{}/{}/[{}]/{}\"",
                Database::INVALID_FORMAT,
                Database::IMAGE_INFORMATIONS_KEY,
                pid,
                idx,
                Database::IMAGE_INFORMATION_IMAGE_FORMAT_KEY,
            );
            return self.missing_key_default;
        }

        if let Some(b) = img_info.get(Database::IMAGE_INFORMATION_BRIGHTNESS_KEY).and_then(|v| v.as_array()) {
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

            result = bright.check(&self.bright_info);
        }

        if !has_correct_format {
            warn!(
                "{}, except array cantains 100 not-negative integers for \"{}/{}/[{}]/{}\"",
                Database::INVALID_FORMAT,
                Database::IMAGE_INFORMATIONS_KEY,
                pid,
                idx,
                Database::IMAGE_INFORMATION_BRIGHTNESS_KEY,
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
