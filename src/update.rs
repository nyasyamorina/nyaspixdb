use std::{
    collections::HashMap,
    io,
    path::Path,
    time::Duration,
};

use image::{
    DynamicImage,
    GenericImageView,
    ImageFormat,
    ImageReader,
};
use regex::Regex;
use reqwest::{
    blocking::{
        Client,
        Response,
    },
    header::{
        self,
        HeaderValue,
    },
    StatusCode,
};
use serde_json::Value as JsonValue;

use crate::{
    errors::{
        ExecError,
        LoadDatabaseError,
        SaveDatabaseError,
    },
    database::{
        Database,
        JsonObject,
        TagTranslationsMut,
    }
};


pub enum UpdateStrategy {
    New,
    Force,
    Dont,
}
impl UpdateStrategy {
    pub fn from_arg(arg: &str) -> Option<UpdateStrategy> {
        if arg.starts_with('y') || arg.starts_with('Y') {
            Some(UpdateStrategy::New)
        } else if arg.starts_with('f') || arg.starts_with('F') {
            Some(UpdateStrategy::Force)
        } else if arg.starts_with('n') || arg.starts_with('N') {
            Some(UpdateStrategy::Dont)
        } else {
            None
        }
    }

    fn get_or(&self, default: bool) -> bool {
        match self {
            UpdateStrategy::New => default,
            UpdateStrategy::Force => true,
            UpdateStrategy::Dont => false,
        }
    }

    fn get_or_else<F: FnOnce() -> bool>(&self, f: F) -> bool {
        match self {
            UpdateStrategy::New => f(),
            UpdateStrategy::Force => true,
            UpdateStrategy::Dont => false,
        }
    }
}

pub struct Config {
    pub pixiv: String,
    pub database: String,
    pub timeout: Duration,
    pub output: String,
    pub retries: u32,
    pub update_artworks: UpdateStrategy,
    pub update_images: UpdateStrategy,
}

pub fn exec(config: Config) -> Result<(), ExecError> {
    let database_path = Path::new(&config.database);
    let mut database = if database_path.is_file() {
        let db = Database::load(database_path).map_err(|err| {
            match err {
                LoadDatabaseError::FileError(err) => error!(
                    "failed to open database file \"{}\": {}", config.database, err,
                ),
                LoadDatabaseError::JsonError(err) => error!(
                    "faied to parse database json: {}", err,
                ),
            }
            ExecError {}
        })?;
        debug!("loading database \"{}\" success", config.database);
        db
    } else {
        Database::new()
    };
    if !config.output.eq_ignore_ascii_case(&config.database) {
        database.changed = true;
    }

    let pixiv_folder = PixivFolder::load(&config.pixiv).map_err(|e| {
        error!("failed to load images from pixiv folder \"{}\": {}", config.pixiv, e);
        ExecError {}
    })?;
    info!("find {} pids and {} images in pixiv folder \"{}\"", pixiv_folder.images.len(), pixiv_folder.image_count, config.pixiv);

    let mut headers = header::HeaderMap::new();
    headers.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("zh,en;q=0.9,ja;q=0.8"));
    let client = Client::builder()
        .timeout(config.timeout)
        .default_headers(headers)
        .build()
        .map_err(|e| {
            error!("failed to build http client: {}", e);
            ExecError {}
        })?;

    update(&mut database, &pixiv_folder, client, &config).map_err(|e| {
        _ = save(&database, &config.output);
        e
    })?;
    save(&database, &config.output)
}

fn save(database: &Database, path: &str) -> Result<(), ExecError> {
    if database.changed {
        info!("saving database to \"{}\"", path);
        database.save(path).map_err(|err| {
            match err {
                SaveDatabaseError::FileError(err) => error!(
                    "failed to create database file \"{}\": {}", path, err,
                ),
                SaveDatabaseError::JsonError(err) => error!(
                    "faied to stringify database json: {}", err,
                ),
                SaveDatabaseError::FinishError(err) => error!(
                    "failed to finish database file: {}", err,
                )
            }
            ExecError {}
        })?;
    }
    Ok(())
}


struct PixivFolder {
    path: String,
    image_count: usize,
    images: HashMap<String, Vec<String>>,
}
impl PixivFolder {
    fn load(path: &str) -> io::Result<Self> {
        let mut images = HashMap::new();
        let mut image_count = 0;

        let parse_pid_regs = &[
            Regex::new(r"([0-9]+)(?:\.|_)").unwrap(),
        ];

        for may_entry in Path::new(path).read_dir()? {
            let entry = match may_entry {
                Ok(e) => e,
                Err(e) => {
                    warn!("failed to get file entry: {}", e);
                    continue;
                },
            };
            let os_file_name = entry.file_name();
            let file_name = match os_file_name.to_str() {
                Some(s) => s,
                None => {
                    warn!("invalid utf-8 file name: \"{:?}\"", os_file_name);
                    continue;
                },
            };
            let may_pid = parse_pid_regs.iter()
                .find_map(|r| r.captures(file_name)
                    .and_then(|c| c.get(1)
                        .map(|m| m.as_str()))
                );
            let pid = match may_pid {
                Some(p) => {
                    debug!("parse pid {} in \"{}\"", p, file_name);
                    p
                },
                None => {
                    warn!("cannot parse pid in \"{}\"", file_name);
                    continue;
                },
            };
            assert!(pid.parse::<u64>().is_ok());

            images.entry(pid.to_string())
                .or_insert_with(|| Vec::new())
                .push(file_name.to_string());
            image_count += 1;
        }

        Ok(Self { path: path.to_string(), image_count, images })
    }
}


fn update(database: &mut Database, pixiv_folder: &PixivFolder, client: Client, config: &Config) -> Result<(), ExecError> {
    let (
        mut artworks,
        mut tag_translations,
        mut image_informations
    ) = database.split_mut().map_err(|e| {
        error!("{}: {}", Database::INVALID_FORMAT, e);
        ExecError {}
    })?;
    if config.update_images.get_or(false) { // image infos are not worth to keep
        image_informations.clear();
    }

    for (pid, images) in pixiv_folder.images.iter() {
        if config.update_artworks.get_or_else(|| !artworks.contains(pid)) {
            let mut json = get_ajax_json(&client, pid, config.retries)?;
            if json.reduce(&mut tag_translations) {
                artworks.update(pid, json.entry);
            }
        }

        for file_name in images.iter() {
            if config.update_images.get_or_else(|| !image_informations.contains(pid, file_name)) {
                let (f, img) = match get_image_decoder(&pixiv_folder.path, file_name) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                let d = img.dimensions();
                let l = if f == ImageFormat::Gif {
                    None
                } else {
                    Some(count_brightness(img))
                };
                let img_info = build_img_info(f, d, l);
                if let Err(e) = image_informations.update(pid, file_name, img_info) {
                    error!("{}: {}", Database::INVALID_FORMAT, e);
                    return Err(ExecError {})
                }
            }
        }
    }
    Ok(())
}


const AJAX: &str = "https://www.pixiv.net/ajax/illust/";

fn get_ajax_json<'a>(client: &Client, pid: &'a str, retries: u32) -> Result<ResponseJson<'a>, ExecError> {
    let mut retry_count = 0;
    let url = [AJAX, pid].concat();

    info!("requesting json from pid {}", pid);
    loop {
        retry_count += 1;
        if retry_count > retries {
            error!("maximun reties {} reached", retries);
            return Err(ExecError {});
        }
        match client.get(&url).send() {
            Ok(r) => match r.status() {
                StatusCode::NOT_FOUND => return Ok(ResponseJson::new_404(pid)),
                StatusCode::OK => if let Ok(j) = ResponseJson::new(pid, r) {
                    return Ok(j);
                },
                _ => warn!("unexpect returned status code: {}", r.status()),
            },
            Err(e) => warn!("failed to request json from pid {}: {}", pid, e.without_url()),
        }
    }
}

struct ResponseJson<'a> {
    pid: &'a str,
    entry: JsonObject,
}
impl<'a> ResponseJson<'a> {
    const DROP_KEYS: &'static [&'static str] = &["zoneConfig", "noLoginData", "userIllusts", "extraData", "urls"];

    fn new(pid: &'a str, r: Response) -> Result<Self, ()> {
        serde_json::from_reader(r)
            .map_err(|e| warn!("failed to parse response json from pid {}: {}", pid, e))
            .map(|j| Self { pid, entry: j })
    }

    fn new_404(pid: &'a str) -> Self {
        let mut jo = JsonObject::new();
        jo.insert(Database::ARTWORK_ERROR_KEY.to_string(), true.into());
        jo.insert(Database::ARTWORK_ERROR_MESSAGE_KEY.to_string(), StatusCode::NOT_FOUND.as_str().into());
        Self { pid, entry: jo }
        // note: this json will be reduced to {"error":"404"}
    }

    fn reduce(&mut self, tag_translations: &mut TagTranslationsMut) -> bool {
        let error = self.entry.get(Database::ARTWORK_ERROR_KEY)
            .and_then(|e| e.as_bool())
            .unwrap_or(false);
        if error {
            let message = self.entry.get(Database::ARTWORK_ERROR_MESSAGE_KEY)
                .and_then(|m| m.as_str())
                .unwrap_or("<no message>")
                .to_string();
            self.entry.clear();
            self.entry.insert(Database::ARTWORK_ERROR_KEY.to_string(), message.into());
            return true;
        }
        let may_body = self.entry.remove("body")
            .and_then(|b| match b {
                JsonValue::Object(o) => Some(o),
                _ => None,
            });
        self.entry = match may_body {
            Some(b) => b,
            None => {
                error!("failed to find \"body\" key in response json from pid {}", self.pid);
                return false
            },
        };

        for key in Self::DROP_KEYS {
            self.entry.remove(*key);
        }
        match self.entry.get_mut(Database::ARTWORK_TAGS_KEY) {
            Some(tags) => reduce_tags(self.pid, tags, tag_translations),
            None => warn!("missing \"{}\" key in artwork json from pid {}", Database::ARTWORK_TAGS_KEY, self.pid),
        }
        true
    }
}

fn reduce_tags(pid: &str, tags: &mut JsonValue, tag_translations: &mut TagTranslationsMut) {
    let may_actual_tags = tags.as_object()
        .and_then(|o| o.get("tags"))
        .and_then(|t| t.as_array());
    let actual_tags = match may_actual_tags {
        Some(i) => i,
        None => {
            warn!("missing \"tags/tags\" array in artwork json from pid {}", pid);
            return;
        },
    };
    let mut reduced = Vec::with_capacity(actual_tags.len());

    for (idx, tag) in actual_tags.iter().enumerate() {
        let may_tagtag = tag.as_object()
            .and_then(|o| o.get("tag"))
            .and_then(|t| t.as_str());
        let tagtag = match may_tagtag {
            Some(s) => s,
            None => {
                warn!("missing \"tags/tags/[{}]/tag\" string in artwork json from pid {}", idx, pid);
                continue;
            },
        };
        reduced.push(JsonValue::String(tagtag.to_string()));

        let tanslation = tag.as_object()
            .unwrap()
            .get("translation")
            .and_then(|t| t.as_object())
            .and_then(|t| {
                let expect_trans = ["zh", "en"].iter().find_map(|lang| {
                    t.get(*lang).and_then(|l| l.as_str())
                });
                expect_trans.or_else(|| { // find another language that not expect
                    t.iter()
                    .find_map(|p| {
                        p.1.as_str()
                    })
                })
            });
        tag_translations.update(tagtag, tanslation);
    }
    *tags = reduced.into();
}


fn get_image_decoder(pixiv: &str, file_name: &str) -> Result<(ImageFormat, DynamicImage), ()> {
    let image_path = Path::new(pixiv).join(file_name);
    let img = ImageReader::open(image_path).map_err(|e| {
        warn!("failed to open image file \"{}\": {}", file_name, e);
        ()
    })?;
    let path_format = img.format();
    let img = img.with_guessed_format().map_err(|e| {
        warn!("failed to read image file \"{}\": {}", file_name, e);
        ()
    })?;
    let guessed_format = img.format().ok_or_else(|| {
        warn!("failed to determited image format in image file \"{}\"", file_name);
        ()
    })?;
    if let Some(pf) = path_format {
        if pf != guessed_format {
            warn!("image file \"{}\" has image format {}", file_name, guessed_format.extensions_str()[0]);
        }
    }
    info!("decoding image \"{}\"", file_name);
    let img = img.decode().map_err(|e| {
        warn!("failed to decode image \"{}\": {}", file_name, e);
        ()
    })?;
    Ok((guessed_format, img))
}

fn count_brightness(img: DynamicImage) -> [usize; 100] {
    let mut counter = [0; 100];
    img.into_luma16()
        .iter()
        .for_each(|l| {
            const SCALAR: f32 = 100.0 / ((u16::MAX as f32) + 1.0);
            let index = ((*l as f32) * SCALAR).floor() as usize;
            counter[index] += 1;
        });
    counter
}

fn build_img_info(f: ImageFormat, d: (u32, u32), l: Option<[usize; 100]>) -> JsonObject {
    let mut jo = JsonObject::new();
    jo.insert(Database::IMAGE_INFORMATION_IMAGE_FORMAT_KEY.to_string(), f.extensions_str()[0].into());
    jo.insert(Database::IMAGE_INFORMATION_WIDTH_KEY.to_string(), d.0.into());
    jo.insert(Database::IMAGE_INFORMATION_HEIGHT_KEY.to_string(), d.1.into());
    if let Some(l) = l {
        jo.insert(Database::IMAGE_INFORMATION_BRIGHTNESS_KEY.to_string(), l.into());
    }
    jo
}
