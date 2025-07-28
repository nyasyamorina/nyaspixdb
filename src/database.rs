use std::path::Path;
use serde_json::{
    Value as JsonValue,
    Map as JsonMap,
};

use crate::errors::{
    DatabaseFormatError,
    LoadDatabaseError,
    SaveDatabaseError,
};

pub type JsonObject = JsonMap<String, JsonValue>;


pub struct Database {
    pub changed: bool,
    entry: JsonObject,
}
impl Database {
    pub fn new() -> Self {
        let mut entry = JsonObject::new();
        entry.insert("artworks".to_string(), JsonObject::new().into());
        entry.insert("tag_translations".to_string(), JsonObject::new().into());
        entry.insert("image_infomations".to_string(), JsonObject::new().into());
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

    pub fn slip_mut(&mut self) -> Result<(Artworks, TagTranslations, ImageInfomations), DatabaseFormatError> {
        let artworks = self.get_or_put_object("artworks")? as *mut JsonObject;
        let tag_translations = self.get_or_put_object("tag_translations")? as *mut JsonObject;
        let image_infomations = self.get_or_put_object("image_infomations")? as *mut JsonObject;
        let changed = &mut self.changed as *mut bool;
        unsafe { Ok((
            Artworks { entry: artworks.as_mut().unwrap(), database_changed: changed.as_mut().unwrap() },
            TagTranslations { entry: tag_translations.as_mut().unwrap(), database_changed: changed.as_mut().unwrap() },
            ImageInfomations { entry: image_infomations.as_mut().unwrap(), database_changed: changed.as_mut().unwrap() },
        )) }
    }

    fn get_or_put_object(&mut self, key: &str) -> Result<&mut JsonObject, DatabaseFormatError> {
        self.entry.entry(key)
            .or_insert_with(|| {
                self.changed = true;
                JsonObject::new().into()
            })
            .as_object_mut()
            .ok_or(DatabaseFormatError {})
    }
}


pub struct Artworks<'a> {
    entry: &'a mut JsonObject,
    database_changed: &'a mut bool,
}
impl<'a> Artworks<'a> {
    pub fn contains(&self, pid: &str) -> bool {
        self.entry.contains_key(pid)
    }

    pub fn update(&mut self, pid: &str, artwork: Artwork) {
        self.entry.insert(pid.to_string(), artwork.entry.into());
        *self.database_changed = true; // compare JsonObject is too complecate
    }
}

pub struct TagTranslations<'a> {
    entry: &'a mut JsonObject,
    database_changed: &'a mut bool,
}
impl<'a> TagTranslations<'a> {
    pub fn update(&mut self, tag: &str, tanslation: &str) {
        match self.entry.insert(tag.to_string(), tanslation.to_string().into()) {
            None => *self.database_changed = true,
            Some(old_trans) => {
                let is_the_same = old_trans.as_str()
                    .map_or(false, |s| s.eq(tanslation));
                *self.database_changed |= !is_the_same;
            }
        }
    }
}

pub struct ImageInfomations<'a> {
    entry: &'a mut JsonObject,
    database_changed: &'a mut bool,
}


pub struct Artwork {
    pub entry: JsonObject,
}
