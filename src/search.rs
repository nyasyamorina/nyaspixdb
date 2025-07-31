use std::{
    collections::HashMap,
    fs::File,
    path::Path,
};

use same_file::is_same_file;
use serde_json::Value as JsonValue;

use crate::{
    database::{
        Artworks,
        Database,
        ImageInfomations,
        JsonObject,
    },
    errors::{
        ExecError,
        LoadDatabaseError,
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
    comp: BrightnessCompare,
    threshold: usize,
}
impl AverageBrightness {
    fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.as_bytes().iter();
        let comp = BrightnessCompare::parse(*iter.next()?)?;
        Some(Self { comp, threshold: parse_precentage_number(iter.as_slice())? })
    }

    fn check(&self, b: &[u64; 100]) -> bool {
        let darker = sum(&b[0..self.threshold]);
        let exact = b.get(self.threshold).unwrap_or(&0);
        let brighter = sum(&b[self.threshold + 1 .. 100]);
        match self.comp {
            BrightnessCompare::Brighter => *exact + brighter >= darker,
            BrightnessCompare::Darker => *exact + darker >= brighter,
        }
    }
}

struct ProportionBrightness {
    comp: BrightnessCompare,
    threshold: usize,
    proportion: u64,
}
impl ProportionBrightness {
    fn check(&self, b: &[u64; 100]) -> bool {
        let darker = sum(&b[0..self.threshold]);
        let exact = b.get(self.threshold).unwrap_or(&0);
        let brighter = sum(&b[self.threshold + 1 .. 100]);
        let (p, n) = match self.comp {
            BrightnessCompare::Brighter => (brighter, darker),
            BrightnessCompare::Darker => (darker, brighter),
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
            let p = parse_precentage_number(p.as_bytes())?;
            Some(AverageOrProportion::Proportion(ProportionBrightness {
                comp: a.comp, threshold: a.threshold, proportion: p as u64,
            }))
        } else {
            Some(AverageOrProportion::Average(a))
        }
    }
}

enum BrightnessCompare {
    Brighter,
    Darker,
}
impl BrightnessCompare {
    fn parse(c: u8) -> Option<Self> {
        match c {
            b'>' => Some(Self::Brighter),
            b'<' => Some(Self::Darker),
            _ => None,
        }
    }
}

fn parse_precentage_number(arg: &[u8]) -> Option<usize> {
    let mut iter = arg.iter();
    let mut threshold = 0;
    while let Some(n) = iter.next() {
        if !(b'0' <= *n && *n <= b'9') {
            return None;
        }
        threshold = threshold * 10 + (*n - b'0') as u16;
        if !(threshold <= 100) {
            return None;
        }
    }
    Some(threshold as usize)
}

struct ImageChecker {
    bright_info: Box<[u64; 100]>,
    bright: BrightnessChecker,
}
impl ImageChecker {
    fn check(&mut self, pid: &str, img_info: &JsonObject) -> bool {
        self.check_brightness(pid, img_info)
    }

    fn check_brightness(&mut self, pid: &str, img_info: &JsonObject) -> bool {
        let mut has_correct_format = false;
        let mut result = true;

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


pub struct Config {
    pub database: String,
    pub output: String,
    pub continue_from: Option<String>,
    pub pixiv_and_output: Option<(String, String)>,

    pub bright: BrightnessChecker,
}

pub fn exec(config: Config) -> Result<(), ExecError> {
    let database = Database::load(&config.database).map_err(|e| {
        match e {
            LoadDatabaseError::FileError(err) => error!(
                "failed to open database file \"{}\": {}", config.database, err,
            ),
            LoadDatabaseError::JsonError(err) => error!(
                "faied to parse database json: {}", err,
            ),
        }
        ExecError {}
    })?;

    let mut result = match config.continue_from {
        Some(s) => SearchResult::load(&s)?,
        None => SearchResult::collect_from(&database)?,
    };

    let image_checker = ImageChecker {
        bright_info: unsafe { Box::new_uninit().assume_init() },
        bright: config.bright,
    };

    search(database, &mut result, image_checker).map_err(|e| {
        _ = save(&result, &config.output, config.pixiv_and_output.as_ref());
        e
    })?;
    save(&result, &config.output, config.pixiv_and_output.as_ref())
}

fn save(result: &SearchResult, result_output: &str, pixiv_and_output: Option<&(String, String)>) -> Result<(), ExecError> {
    result.save(result_output)?;
    if let Some((pixiv, image_output)) = pixiv_and_output {
        let pp = Path::new(pixiv);
        let iop = Path::new(image_output);
        if !pp.is_dir() {
            error!("pixiv forlder \"{}\" not found", pixiv);
            return Err(ExecError {});
        }
        std::fs::create_dir_all(image_output).map_err(|e| {
            error!("failed to make directory \"{}\": {}", image_output, e);
            ExecError {}
        })?;

        match is_same_file(&["./", pixiv].concat(), &["./", image_output].concat()) {
            Ok(b) => if b {
                warn!("pixiv folder and image output folder is the same, skip image coping");
                return Ok(());
            },
            Err(e) => {
                error!("failed to check folder \"{}\" or \"{}\": {}", pixiv, image_output, e);
                return Err(ExecError {});
            },
        }

        for (_, images) in &result.pid_images {
            for image in images {
                if let Err(e) = std::fs::copy(pp.join(image), iop.join(image)) {
                    warn!("failed to copy image \"{}\": {}", image, e);
                }
            }
        }
    }
    Ok(())
}


fn search(database: Database, result: &mut SearchResult, mut image_checker: ImageChecker) -> Result<(), ExecError> {
    let (
        artworks,
        tag_translations,
        image_informations,
    ) = database.split().unwrap();

    //result.remove_pids(&artworks);
    result.remove_images(&image_informations, &mut image_checker);
    Ok(())
}


struct SearchResult {
    pid_images: HashMap<String, Vec<String>>,
}
impl SearchResult {
    fn load(path: &str) -> Result<Self, ExecError> {
        let file = File::open(path).map_err(|e| {
            error!("failed to open search result json: {}", e);
            ExecError {}
        })?;
        let obj: JsonObject = serde_json::from_reader(file).map_err(|e| {
            error!("fsiled to parse search result json: {}", e);
            ExecError {}
        })?;

        let mut pid_images = HashMap::with_capacity(obj.len());
        for (key, imgs) in obj {
            let imgs = match imgs {
                JsonValue::Array(a) => a,
                _ => {
                    error!("invalid format in search reasult json: expect array for \"{}\"", key);
                    return Err(ExecError {});
                },
            };

            let images = pid_images.entry(key.clone())
                .or_insert_with(|| Vec::with_capacity(imgs.len()));
            for img in imgs {
                let img = match img {
                    JsonValue::String(s) => s,
                    _ => {
                        error!("invalid format in search reasult json: expect string for \"{}\"", key);
                        return Err(ExecError {});
                    },
                };
                images.push(img);
            }
        }
        Ok(Self { pid_images })
    }

    fn collect_from(database: &Database) -> Result<Self, ExecError> {
        let (
            artworks,
            _,
            image_informations,
        ) = database.split().map_err(|e| {
            error!("{}: {}", Database::INVALID_FORMAT, e);
            ExecError {}
        })?;

        let mut pid_images = HashMap::with_capacity(image_informations.len());

        for (pid, img_infos) in image_informations.iter() {
            let img_infos = match img_infos {
                JsonValue::Array(a) => a,
                _ => {
                    warn!("{}: expect array for {}/{}", Database::INVALID_FORMAT, Database::IMAGE_INFOMATIONS_KEY, pid);
                    continue;
                }
            };

            let images = pid_images.entry(pid.clone())
                .or_insert_with(|| Vec::with_capacity(img_infos.len()));
            for img_info in img_infos.iter() {
                let img_info = match img_info {
                    JsonValue::Object(o) => o,
                    _ => {
                        warn!("{}: expect object for \"{}/{}/<array index>\"", Database::INVALID_FORMAT, Database::IMAGE_INFOMATIONS_KEY, pid);
                        continue;
                    },
                };
                let may_file_name = img_info.get(Database::IMAGE_INFOMATION_FILE_NAME_KEY)
                    .and_then(|v| v.as_str());
                let file_name = match may_file_name {
                    Some(s) => s,
                    None => {
                        warn!(
                            "{}: expect string for \"{}/{}/<array index>/{}\"",
                            Database::INVALID_FORMAT,
                            Database::IMAGE_INFOMATIONS_KEY,
                            pid,
                            Database::IMAGE_INFOMATION_FILE_NAME_KEY,
                        );
                        continue;
                    }
                };
                images.push(file_name.to_string());
            }
        }
        for (pid, _) in artworks.iter() {
            pid_images.entry(pid.clone())
                .or_insert_with(|| {
                    info!(
                        "pid {} is not found in \"{}\" but is found in \"{}\" in database json",
                        pid,
                        Database::IMAGE_INFOMATIONS_KEY,
                        Database::ARTWORKS_KEY,
                    );
                    Vec::new()
                });
        }

        Ok(Self { pid_images })
    }

    fn save(&self, path: &str) -> Result<(), ExecError> {
        let file = File::create(path).map_err(|e| {
            error!("failed to craete search result file \"{}\": {}", path, e);
            ExecError {}
        })?;
        serde_json::to_writer(file, &self.pid_images).map_err(|e| {
            error!("failed to stringify search result: {}", e);
            ExecError {}
        })
    }

    fn remove_pids<'a>(&mut self, artworks: &Artworks<'a>) {
        let mut remove_pids = Vec::<&str>::new();
        for (pid, _) in &self.pid_images {
            let artwork = match artworks.get(pid) {
                Some(a) => a,
                None => {
                    warn!("expect object for \"{}/{}\" in database", Database::ARTWORKS_KEY, pid);
                    continue;
                },
            };

            if let Some(tags) = artwork.get(Database::ARTWORK_TAGS_KEY) {
                if let Some(tags) = tags.as_array() {
                    for tag in tags {
                        if let Some(tag) = tag.as_str() {
                            todo!()
                        } else {
                            warn!(
                                "{}: expect string for \"{}/{}/{}/<array index>\"",
                                Database::INVALID_FORMAT,
                                Database::ARTWORKS_KEY,
                                pid,
                                Database::ARTWORK_TAGS_KEY,
                            );
                        }
                    }
                } else {
                    warn!("{}: expect array for \"{}/{}/{}\"", Database::INVALID_FORMAT, Database::ARTWORKS_KEY, pid, Database::ARTWORK_TAGS_KEY);
                }
            } else {
                warn!("missing key {} in \"{}/{}\" in database json", Database::ARTWORK_TAGS_KEY, Database::ARTWORKS_KEY, pid);
            }
        }

        for pid in remove_pids {
            self.pid_images.remove(pid);
        }
    }

    fn remove_images<'a>(&mut self, image_informations: &ImageInfomations<'a>, image_checker: &mut ImageChecker) {
        let mut remove_img_idxs = Vec::new();
        for (pid, images) in &mut self.pid_images {
            remove_img_idxs.clear();

            for (idx, image) in images.iter().enumerate() {
                let image_info = match image_informations.get(pid, image) {
                    None => {
                        warn!(
                            "expect string value \"{}\" for \"{}/{}/<array index>/{}\"",
                            image,
                            Database::IMAGE_INFOMATIONS_KEY,
                            pid,
                            Database::IMAGE_INFOMATION_FILE_NAME_KEY,
                        );
                        continue;
                    },
                    Some(i) => i,
                };
                if !image_checker.check(pid, image_info) {
                    remove_img_idxs.push(idx);
                }
            }

            for idx in remove_img_idxs.iter().rev() {
                images.swap_remove(*idx);
            }
        }
    }
}


fn sum(b: &[u64]) -> u64 {
    let mut total = 0;
    for bb in b {
        total += *bb;
    }
    total
}
