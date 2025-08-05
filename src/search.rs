use std::{
    collections::HashMap,
    fs::File,
    path::Path,
};

use same_file::is_same_file;
use serde_json::Value as JsonValue;

mod common;
pub mod artwork;
pub mod image_info;

use crate::{
    database::{
        Artworks,
        Database,
        ImageInformations,
        JsonObject,
    },
    errors::{
        ExecError,
        LoadDatabaseError,
    },
    search::{
        artwork::{
            ArtworkChecker,
            RegexChecker,
            UserIdChecker,
            LikesChecker,
            DateChecker,
            TagsChecker,
        },
        image_info::{
            AspectRatioChecker,
            BrightnessChecker,
            DimensionChecker,
            ImageInfoChecker,
        },
    },
};


pub struct Config {
    pub database: String,
    pub output: String,
    pub continue_from: Option<String>,
    pub pixiv_and_output: Option<(String, String)>,

    pub pid: Option<u32>,
    pub title: RegexChecker,
    pub user_id: UserIdChecker,
    pub user: RegexChecker,
    pub likes: LikesChecker,
    pub date: DateChecker,
    pub description: RegexChecker,
    pub tags: TagsChecker,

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

    let may_pid = config.pid.map(|u| u.to_string());
    let mut result = match config.continue_from {
        Some(s) => SearchResult::load(&s, may_pid.as_ref())?,
        None => SearchResult::collect_from(&database, may_pid.as_ref())?,
    };

    let artwork_checker = if may_pid.is_some() {
        None
    } else {
        Some(ArtworkChecker::new(
            false,
            config.title,
            config.user_id,
            config.user,
            config.likes,
            config.date,
            config.description,
            config.tags,
        ))
    };
    let image_info_checker = ImageInfoChecker::new(
        false, // maybe can provide a arg in program input?
        config.bright,
        config.dimension,
        config.aspect_ratio,
    );

    search(database, &mut result, artwork_checker, image_info_checker).map_err(|e| {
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

        match is_same_file(pixiv, image_output) {
            Ok(b) => if b {
                warn!("pixiv folder and image output folder is the same, skip image coping");
                return Ok(());
            },
            Err(e) => {
                println!("failed to check folder \"{}\" and \"{}\" are the same or not: {}", pixiv, image_output, e);
                println!("WARN: if \"{}\" and \"{}\" are the same, continue to copy may cause files to be trimmed", pixiv, image_output);
                println!("continue to copy images? (y/n, default: n)");
                let mut ans = String::new();
                std::io::stdin().read_line(&mut ans).map_err(|e| {
                    error!("failed to read standard input: {}", e);
                    ExecError {}
                })?;
                if !ans.trim().starts_with('y') {
                    return Ok(());
                }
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


fn search(
    database: Database,
    result: &mut SearchResult,
    artwork_checker: Option<ArtworkChecker>,
    mut image_info_checker: ImageInfoChecker,
) -> Result<(), ExecError> {
    let (
        artworks,
        tag_translations,
        image_informations,
    ) = database.split().map_err(|e| {
        error!("{}: {}", Database::INVALID_FORMAT, e);
        ExecError {}
    })?;

    if let Some(mut artwork_checker) = artwork_checker {
        if artwork_checker.is_empty() {
            // do nothing
        } else if artwork_checker.is_unpassable() {
            result.pid_images.clear();
        } else {
            artwork_checker.process_tag_translations(&tag_translations);
            result.remove_pids(&artworks, &mut artwork_checker);
        }
    }

    if image_info_checker.is_empty() {
        // do nothing
    } else if image_info_checker.is_unpassable() {
        for (_, images) in &mut result.pid_images {
            images.clear();
        }
    } else {
        result.remove_images(&image_informations, &mut image_info_checker);
    }
    Ok(())
}


struct SearchResult {
    pid_images: HashMap<String, Vec<String>>,
}
impl SearchResult {
    fn load(path: &str, may_pid: Option<&String>) -> Result<Self, ExecError> {
        let file = File::open(path).map_err(|e| {
            error!("failed to open search result json: {}", e);
            ExecError {}
        })?;
        let mut obj: JsonObject = serde_json::from_reader(file).map_err(|e| {
            error!("fsiled to parse search result json: {}", e);
            ExecError {}
        })?;

        let mut this = Self { pid_images: HashMap::new() };
        if let Some(pid) = may_pid {
            let mut this = Self { pid_images: HashMap::with_capacity(1) };
            match obj.remove(pid) {
                Some(v) => {
                    this.insert_last(pid, v)?;
                },
                None => warn!("last search result json does not contains pid {}", pid),
            };
        } else {
            this.pid_images.reserve(obj.len());
            for (pid, images) in obj {
                this.insert_last(&pid, images)?;
            }
        }
        Ok(this)
    }

    fn insert_last(&mut self, pid: &str, images: JsonValue) -> Result<(), ExecError> {
        let imgs = match images {
            JsonValue::Array(a) => a,
            _ => {
                error!("invalid format in last search reasult json: expect array for \"{}\"", pid);
                return Err(ExecError {});
            },
        };

        let images = self.pid_images.entry(pid.to_string())
            .or_insert_with(|| Vec::with_capacity(imgs.len()));
        for img in imgs {
            let img = match img {
                JsonValue::String(s) => s,
                _ => {
                    error!("invalid format in last search reasult json: expect string for \"{}\"", pid);
                    return Err(ExecError {});
                },
            };
            images.push(img);
        }
        Ok(())
    }

    fn collect_from(database: &Database, may_pid: Option<&String>) -> Result<Self, ExecError> {
        let (
            artworks,
            _,
            image_informations,
        ) = database.split().map_err(|e| {
            error!("{}: {}", Database::INVALID_FORMAT, e);
            ExecError {}
        })?;

        let mut this = Self { pid_images: HashMap::new() };
        if let Some(pid) = may_pid {
            if let Some(img_infos) = image_informations.get_pid(pid) {
                this.insert_database_img_infos(pid, img_infos)?;
            } else if let Some(_) = artworks.get(pid) {
                this.insert_database_artwork(pid);
            } else {
                warn!(
                    "pid {} cannot found in both \"{}\" and \"{}\" in database json",
                    pid,
                    Database::IMAGE_INFORMATIONS_KEY,
                    Database::ARTWORKS_KEY,
                );
            }
        } else {
            this.pid_images.reserve(image_informations.len());
            for (pid, img_infos) in image_informations.iter() {
                this.insert_database_img_infos(pid, img_infos)?
            }
            for (pid, _) in artworks.iter() {
                this.insert_database_artwork(pid);
            }
        }
        Ok(this)
    }

    fn insert_database_img_infos(&mut self, pid: &str, img_infos: &JsonValue) -> Result<(), ExecError> {
        let img_infos = match img_infos {
            JsonValue::Array(a) => a,
            _ => {
                warn!("{}: expect array for {}/{}", Database::INVALID_FORMAT, Database::IMAGE_INFORMATIONS_KEY, pid);
                return Ok(());
            }
        };

        let images = self.pid_images.entry(pid.to_string())
            .or_insert_with(|| Vec::with_capacity(img_infos.len()));
        for (idx, img_info) in img_infos.iter().enumerate() {
            let img_info = match img_info {
                JsonValue::Object(o) => o,
                _ => {
                    warn!(
                        "{}: expect object for \"{}/{}/[{}]\"",
                        Database::INVALID_FORMAT,
                        Database::IMAGE_INFORMATIONS_KEY,
                        pid,
                        idx,
                    );
                    continue;
                },
            };
            let may_file_name = img_info.get(Database::IMAGE_INFORMATION_FILE_NAME_KEY)
                .and_then(|v| v.as_str());
            let file_name = match may_file_name {
                Some(s) => s,
                None => {
                    warn!(
                        "{}: expect string for \"{}/{}/[{}]/{}\"",
                        Database::INVALID_FORMAT,
                        Database::IMAGE_INFORMATIONS_KEY,
                        pid,
                        idx,
                        Database::IMAGE_INFORMATION_FILE_NAME_KEY,
                    );
                    continue;
                }
            };
            images.push(file_name.to_string());
        }
        Ok(())
    }

    fn insert_database_artwork(&mut self, pid: &str) {
        self.pid_images.entry(pid.to_string())
            .or_insert_with(|| {
                info!(
                    "pid {} is not found in \"{}\" but is found in \"{}\" in database json",
                    pid,
                    Database::IMAGE_INFORMATIONS_KEY,
                    Database::ARTWORKS_KEY,
                );
                Vec::new()
            });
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

    fn remove_pids<'a>(&mut self, artworks: &Artworks<'a>, artwork_checker: &mut ArtworkChecker) {
        let mut remove_pids = Vec::new();
        for (p_id, _) in &self.pid_images {
            let (pid, artwork) = match artworks.get(p_id) {
                Some(a) => a,
                None => {
                    warn!("expect object for \"{}/{}\" in database", Database::ARTWORKS_KEY, p_id);
                    continue;
                },
            };

            if !artwork_checker.check(pid, artwork) {
                remove_pids.push(pid);
            }
        }

        for pid in remove_pids {
            self.pid_images.remove(pid);
        }
    }

    fn remove_images<'a>(&mut self, image_infos: &ImageInformations<'a>, image_info_checker: &mut ImageInfoChecker) {
        let mut remove_img_idxs = Vec::new();
        for (pid, images) in &mut self.pid_images {
            remove_img_idxs.clear();

            for (sidx, image) in images.iter().enumerate() {
                let (iidx, image_info) = match image_infos.get(pid, image) {
                    None => {
                        warn!(
                            "expect string value \"{}\" for \"{}/{}/<array index>/{}\"",
                            image,
                            Database::IMAGE_INFORMATIONS_KEY,
                            pid,
                            Database::IMAGE_INFORMATION_FILE_NAME_KEY,
                        );
                        continue;
                    },
                    Some(i) => i,
                };
                if !image_info_checker.check(pid, iidx, image_info) {
                    remove_img_idxs.push(sidx);
                }
            }

            for idx in remove_img_idxs.iter().rev() {
                images.swap_remove(*idx);
            }
        }
    }
}
