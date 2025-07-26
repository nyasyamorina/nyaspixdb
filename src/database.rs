use std::path::Path;
use serde_json::{
    Value as JsonValue,
    Map as JsonMap,
};

use crate::errors::{
    LoadDatabaseError, SaveDatabaseError,
};

pub type JsonObject = JsonMap<String, JsonValue>;


pub struct Database {
    entry: JsonObject,
}
impl Database {
    pub fn new() -> Self {
        let mut entry = JsonObject::new();
        entry.insert("artworks".to_string(), JsonValue::Object(JsonObject::new()));
        entry.insert("tag_translations".to_string(), JsonValue::Object(JsonObject::new()));
        entry.insert("image_infomations".to_string(), JsonValue::Object(JsonObject::new()));
        Self { entry }
    }

    pub fn load(path: &Path) -> Result<Self, LoadDatabaseError> {
        let r = singletonzip_rs::Reader::open(path)
            .map_err(|err| LoadDatabaseError::FileError(err))?;
        let entry: JsonObject = serde_json::from_reader(r)
            .map_err(|err| LoadDatabaseError::JsonError(err))?;
        Ok(Self { entry })
    }

    pub fn load_or_new(path: &Path) -> Result<Self, LoadDatabaseError> {
        if path.is_file() {
            Self::load(path)
        } else {
            Ok(Self::new())
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), SaveDatabaseError> {
        let mut w = singletonzip_rs::Writer::create(path)
            .map_err(|err| SaveDatabaseError::FileError(err))?;
        serde_json::to_writer(&mut w, &self.entry)
            .map_err(|err| SaveDatabaseError::JsonError(err))?;
        w.finish()
            .map_err(|err| SaveDatabaseError::FinishError(err))?;
        Ok(())
    }
}
