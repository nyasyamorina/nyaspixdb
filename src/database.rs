use std::path::Path;
use serde_json::{
    Value as JsonValue,
    Map as JsonMap,
};

use crate::errors::{
    DatabaseFormatError, LoadDatabaseError, SaveDatabaseError
};

pub type JsonObject = JsonMap<String, JsonValue>;


pub struct Database {
    pub changed: bool,
    entry: JsonObject,
}
impl Database {
    pub fn new() -> Self {
        let mut entry = JsonObject::new();
        entry.insert("artworks".to_string(), JsonValue::Object(JsonObject::new()));
        entry.insert("tag_translations".to_string(), JsonValue::Object(JsonObject::new()));
        entry.insert("image_infomations".to_string(), JsonValue::Object(JsonObject::new()));
        Self { changed: false, entry }
    }

    pub fn load(path: &Path) -> Result<Self, LoadDatabaseError> {
        let r = singletonzip_rs::Reader::open(path)
            .map_err(|err| LoadDatabaseError::FileError(err))?;
        let entry: JsonObject = serde_json::from_reader(r)
            .map_err(|err| LoadDatabaseError::JsonError(err))?;
        Ok(Self { changed: false, entry })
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

    pub fn artworks_mut(&mut self) -> Result<Artworks, DatabaseFormatError> {
        self.get_or_put_object("artworks")
            .map(|o| Artworks { entry: o })
    }

    pub fn tag_translations_mut(&mut self) -> Result<TagTranslations, DatabaseFormatError> {
        self.get_or_put_object("tag_translations")
            .map(|o| TagTranslations { entry: o })
    }

    pub fn image_infomations_mut(&mut self) -> Result<ImageInfomations, DatabaseFormatError> {
        self.get_or_put_object("image_infomations")
            .map(|o| ImageInfomations { entry: o })
    }

    fn get_or_put_object(&mut self, key: &str) -> Result<&mut JsonObject, DatabaseFormatError> {
        self.entry.entry(key)
            .or_insert_with(|| {
                self.changed = true;
                JsonValue::Object(JsonObject::new())
            })
            .as_object_mut()
            .ok_or(DatabaseFormatError {})
    }
}


pub struct Artworks<'a> {
    entry: &'a mut JsonObject,
}

pub struct TagTranslations<'a> {
    entry: &'a mut JsonObject,
}

pub struct ImageInfomations<'a> {
    entry: &'a mut JsonObject,
}
