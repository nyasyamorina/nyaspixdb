pub struct ThresholdChecker {
    pub comp: Comparesion,
    pub threshold: u32,
}
impl ThresholdChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.as_bytes().iter();
        let comp = Comparesion::parse(*iter.next()?)?;
        let threshold = str::from_utf8(iter.as_slice()).ok().and_then(|s| s.parse().ok())?;
        Some(Self { comp, threshold })
    }

    pub fn empty() -> Self {
        Self { comp: Comparesion::Bigger, threshold: 0 }
    }

    pub fn is_empty(&self) -> bool {
        match self.comp {
            Comparesion::Bigger => self.threshold == u32::MIN,
            Comparesion::Smaller => self.threshold == u32::MAX,
        }
    }

    pub fn is_unpassable(&self) -> bool {
        match self.comp {
            Comparesion::Bigger => self.threshold == u32::MAX,
            Comparesion::Smaller => self.threshold == u32::MIN,
        }
    }

    pub fn check(&self, num: u32) -> bool {
        match self.comp {
            Comparesion::Bigger => num >= self.threshold,
            Comparesion::Smaller => num <= self.threshold,
        }
    }
}

pub enum Comparesion {
    Bigger,
    Smaller,
}
impl Comparesion {
    pub fn parse(c: u8) -> Option<Self> {
        match c {
            b'>' => Some(Self::Bigger),
            b'<' => Some(Self::Smaller),
            _ => None,
        }
    }
}
