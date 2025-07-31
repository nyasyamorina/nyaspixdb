use std::{
    collections::HashMap,
    fs::File,
    path::Path,
};

use same_file::is_same_file;
use serde_json::Value as JsonValue;

pub mod image_info;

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
    }, search::image_info::{AspectRatioChecker, BrightnessChecker, DimensionChecker, ImageInfoChecker}
};


pub struct Config {
    pub database: String,
    pub output: String,
    pub continue_from: Option<String>,
    pub pixiv_and_output: Option<(String, String)>,

    pub bright: BrightnessChecker,
    pub dimension: DimensionChecker,
    pub aspect_ratio: AspectRatioChecker,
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

    let image_info_checker = ImageInfoChecker::new(
        config.bright,
        config.dimension,
        config.aspect_ratio,
    );

    if image_info_checker.is_unpassable() {
        result.pid_images.clear();
    } else {
        search(database, &mut result, image_info_checker).map_err(|e| {
            _ = save(&result, &config.output, config.pixiv_and_output.as_ref());
            e
        })?;
    }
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


fn search(database: Database, result: &mut SearchResult, mut image_info_checker: ImageInfoChecker) -> Result<(), ExecError> {
    let (
        artworks,
        tag_translations,
        image_informations,
    ) = database.split().unwrap();

    //result.remove_pids(&artworks);
    result.remove_images(&image_informations, &mut image_info_checker);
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

    fn remove_images<'a>(&mut self, image_infos: &ImageInfomations<'a>, image_info_checker: &mut ImageInfoChecker) {
        let mut remove_img_idxs = Vec::new();
        for (pid, images) in &mut self.pid_images {
            remove_img_idxs.clear();

            for (idx, image) in images.iter().enumerate() {
                let image_info = match image_infos.get(pid, image) {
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
                if !image_info_checker.check(pid, image_info) {
                    remove_img_idxs.push(idx);
                }
            }

            for idx in remove_img_idxs.iter().rev() {
                images.swap_remove(*idx);
            }
        }
    }
}
