use std::path::Path;

use crate::errors::{ExecError, LoadDatabaseError, SaveDatabaseError};
use crate::database::Database;


pub struct Config {
    pub pixiv: String,
    pub database: String,
}

pub fn exec(cfg: Config) -> Result<(), ExecError> {
    let mut database = Database::load_or_new(Path::new(&cfg.database)).map_err(|err| {
        match err {
            LoadDatabaseError::FileError(err) => error!(
                "failed to open database file \"{}\": {}", cfg.database, err,
            ),
            LoadDatabaseError::JsonError(err) => error!(
                "faied to parse database json: {}", err,
            ),
        }
        ExecError {}
    })?;

    database.save(Path::new(&cfg.database)).map_err(|err| {
        match err {
            SaveDatabaseError::FileError(err) => error!(
                "failed to open database file \"{}\": {}", cfg.database, err,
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

    Ok(())
}



