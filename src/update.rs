use std::{fs::FileType, path::Path, collections::HashMap, io, time::Duration};

use regex::Regex;
use reqwest::blocking::{Client, Response};
use reqwest::header::HeaderValue;
use reqwest::{header, StatusCode};
use serde_json::{Value as JsonValue};

use crate::errors::{ExecError, LoadDatabaseError, SaveDatabaseError};
use crate::database::{Artwork, Database, JsonObject, TagTranslations};


pub struct Config {
    pub pixiv: String,
    pub database: String,
    pub timeout: Duration,
    pub retries: u32,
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
        info!("loading database \"{}\" success", config.database);
        db
    } else {
        Database::new()
    };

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

    update(&mut database, &pixiv_folder, client, config.retries).map_err(|e| {
        _ = save_if_changed(&database, &config.database);
        e
    })?;
    save_if_changed(&database, &config.database)
}

fn save_if_changed(database: &Database, path: &str) -> Result<(), ExecError> {
    if database.changed {
        debug!("saving database to \"{}\"", path);
        database.save(Path::new(path)).map_err(|err| {
            match err {
                SaveDatabaseError::FileError(err) => error!(
                    "failed to open database file \"{}\": {}", path, err,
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
    image_count: usize,
    images: HashMap<String, Vec<(String, FileType)>>,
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
            let file_type = match entry.file_type() {
                Ok(t) => {
                    t
                },
                Err(e) => {
                    warn!("failed to get file type from \"{}\": {}", file_name, e);
                    continue;
                },
            };
            let may_pid = parse_pid_regs.iter()
                .find_map(|r| r.captures(file_name)
                    .and_then(|c| c.get(1)
                        .map(|m| m.as_str()))
                );
            let pid = match may_pid {
                Some(p) => p,
                None => {
                    warn!("cannot parse pid in \"{}\"", file_name);
                    continue;
                },
            };
            assert!(pid.parse::<u64>().is_ok());

            images.entry(pid.to_string())
                .or_insert(Vec::new())
                .push((file_name.to_string(), file_type));
            image_count += 1;
        }

        Ok(Self { image_count, images })
    }
}


fn update(database: &mut Database, pixiv_folder: &PixivFolder, client: Client, retries: u32) -> Result<(), ExecError> {
    let (
        mut artworks,
        mut tag_translations,
        mut image_infomations
    ) = database.slip_mut().map_err(|_| {
        error!("invalid format in database");
        ExecError {}
    })?;

    for (pid, images) in pixiv_folder.images.iter() {
        if !artworks.contains(pid) {
            let json = get_ajax_json(&client, pid, retries)?;
            let artwork = match json.reduce_to(&mut tag_translations) {
                Ok(a) => a,
                Err(_) => continue,
            };
            artworks.update(pid, artwork);
        }
    }
    Ok(())
}


const AJAX: &str = "https://www.pixiv.net/ajax/illust/";

fn get_ajax_json(client: &Client, pid: &str, retries: u32) -> Result<ResponseJson, ExecError> {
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
                StatusCode::NOT_FOUND => return Ok(ResponseJson::new_404()),
                StatusCode::OK => if let Ok(j) = ResponseJson::new(r) {
                    return Ok(j);
                },
                _ => warn!("unexpect returned status code: {}", r.status()),
            },
            Err(e) => warn!("failed to request json from pid {}: {}", pid, e.without_url()),
        }
    }
}

struct ResponseJson {
    entry: JsonObject,
}
impl ResponseJson {
    fn new(r: Response) -> Result<Self, ()> {
        serde_json::from_reader(r)
            .map_err(|e| warn!("failed to parse response json: {}", e))
            .map(|j| Self { entry: j })
    }

    fn new_404() -> Self {
        let mut jo = JsonObject::new();
        jo.insert("error".to_string(), true.into());
        jo.insert("message".to_string(), StatusCode::NOT_FOUND.as_str().into());
        Self { entry: jo }
    }

    fn reduce_to(mut self, tag_translations: &mut TagTranslations) -> Result<Artwork, ()> {
        let error = self.entry.get("error").and_then(|e| e.as_bool()).unwrap_or(false);
        if error {
            let message = self.entry.get("message").and_then(|m| m.as_str()).unwrap_or("<no message>");
            let mut jo = JsonObject::new();
            jo.insert("error".to_string(), message.to_string().into());
            return Ok(Artwork { entry: jo });
        }

        let mut body = self.entry.insert("body".to_string(), None::<()>.into())
            .and_then(|b| match b {
                JsonValue::Object(o) => Some(o),
                _ => None
            })
            .ok_or_else(|| {
                error!("failed to find \"body\" key in response json");
            })?;

        const DROP_KEYS: &[&str] = &["zoneConfig", "noLoginData", "userIllusts", "extraData"];
        for key in DROP_KEYS {
            body.remove(*key);
        }
        match body.get_mut("tags") {
            Some(tags) => reduce_tags(tags, tag_translations),
            None => info!("missing \"tags\" key in artwork json"),
        }
        Ok(Artwork { entry: body })
    }
}

fn reduce_tags(tags: &mut JsonValue, tag_translations: &mut TagTranslations) {
    let may_actual_tags = tags.as_object()
        .and_then(|o| o.get("tags"))
        .and_then(|t| t.as_array());
    let actual_tags = match may_actual_tags {
        Some(i) => i,
        None => {
            info!("missing \"tags/tags\" array in artwork json");
            return;
        },
    };
    let mut reduced = Vec::with_capacity(actual_tags.len());

    for tag in actual_tags {
        let may_tagtag = tag.as_object()
            .and_then(|o| o.get("tag"))
            .and_then(|t| t.as_str());
        let tagtag = match may_tagtag {
            Some(s) => s,
            None => {
                info!("missing \"tags/tags/<array index>/tag\" string in artwork json");
                continue;
            },
        };
        reduced.push(JsonValue::String(tagtag.to_string()));

        tag.as_object()
            .unwrap()
            .get("translation")
            .and_then(|t| t.as_object())
            .and_then(|t| {
                ["zh", "en"].iter().find_map(|lang| {
                    t.get(*lang).and_then(|l| l.as_str())
                })
            })
            .iter()
            .for_each(|trans| {
                tag_translations.update(tagtag, *trans);
            });
    }
    *tags = JsonValue::Array(reduced);
}
