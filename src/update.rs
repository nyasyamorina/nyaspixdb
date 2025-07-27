use std::{fs::FileType, path::Path, collections::HashMap, io};

use regex::Regex;

use crate::errors::{ExecError, LoadDatabaseError, SaveDatabaseError};
use crate::database::Database;


pub struct Config {
    pub pixiv: String,
    pub database: String,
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

    let artworks = database.artworks_mut().map_err(|_| {
        error!("database has wrong format");
        ExecError {}
    })?;
    let tag_translations = database.tag_translations_mut().map_err(|_| {
        error!("database has wrong format");
        ExecError {}
    })?;
    let image_infomations = database.image_infomations_mut().map_err(|_| {
        error!("database has wrong format");
        ExecError {}
    })?;

    let pixiv_folder = PixivFolder::load(&config.pixiv).map_err(|e| {
        error!("failed to load images from pixiv folder \"{}\": {}", config.pixiv, e);
        ExecError {}
    })?;
    info!("find {} pids and {} images in pixiv folder \"{}\"", pixiv_folder.images.len(), pixiv_folder.image_count, config.pixiv);



    if database.changed {
        database.save(Path::new(&config.database)).map_err(|err| {
            match err {
                SaveDatabaseError::FileError(err) => error!(
                    "failed to open database file \"{}\": {}", config.database, err,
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


const AJAX: &str = "https://www.pixiv.net/ajax/illust/";


