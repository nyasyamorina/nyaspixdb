use std::path::Path;

use serde_json::{
    Value as JsonValue,
    Map as JsonMap,
};

use crate::errors::{
    UnexpectValueType,
    LoadDatabaseError,
    SaveDatabaseError,
};

pub type JsonObject = JsonMap<String, JsonValue>;


pub struct Database {
    pub changed: bool,
    entry: JsonObject,
}
impl Database {
    pub const INVALID_FORMAT: &str = "invalid format in database json";

    pub const ARTWORKS_KEY: &str = "artworks";
    pub const ARTWORK_TAGS_KEY: &str = "tags";
    pub const ARTWORK_TITLE_KEY: &str = "illustTitle";
    pub const ARTWORK_USER_ID_KEY: &str = "userId";
    pub const ARTWORK_USER_ACCOUNT_KEY: &str = "userAccount";
    pub const ARTWORK_USER_NAME_KEY: &str = "userName";
    pub const ARTWORK_LIKES_KEY: &str = "likeCount";
    pub const ARTWORK_CRAETE_DATE_KEY: &str = "createDate";
    pub const ARTWORK_UPLOAD_DATE_KEY: &str = "uploadDate";
    pub const ARTWORK_DESCRIPTION_KEY: &str = "description";
    pub const ARTWORK_ERROR_KEY: &str = "error";
    pub const ARTWORK_ERROR_MESSAGE_KEY: &str = "message";
    pub const TAG_TRANSLATIONS_KEY: &str = "tag_translations";
    pub const IMAGE_INFORMATIONS_KEY: &str = "image_informations";
    pub const IMAGE_INFORMATION_FILE_NAME_KEY: &str = "file";
    pub const IMAGE_INFORMATION_BRIGHTNESS_KEY: &str = "brightness";
    pub const IMAGE_INFORMATION_WIDTH_KEY: &str = "width";
    pub const IMAGE_INFORMATION_HEIGHT_KEY: &str = "height";
    pub const IMAGE_INFORMATION_IMAGE_FORMAT_KEY: &str = "format";

    pub fn new() -> Self {
        let mut entry = JsonObject::new();
        entry.insert(Self::ARTWORKS_KEY.to_string(), JsonObject::new().into());
        entry.insert(Self::TAG_TRANSLATIONS_KEY.to_string(), JsonObject::new().into());
        entry.insert(Self::IMAGE_INFORMATIONS_KEY.to_string(), JsonObject::new().into());
        Self { changed: true, entry }
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, LoadDatabaseError> {
        let r = singletonzip_rs::Reader::open(path.as_ref())
            .map_err(|err| LoadDatabaseError::FileError(err))?;
        let entry: JsonObject = serde_json::from_reader(r)
            .map_err(|err| LoadDatabaseError::JsonError(err))?;
        Ok(Self { changed: false, entry })
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveDatabaseError> {
        let mut w = singletonzip_rs::Writer::create(path.as_ref())
            .map_err(|err| SaveDatabaseError::FileError(err))?;
        serde_json::to_writer(&mut w, &self.entry)
            .map_err(|err| SaveDatabaseError::JsonError(err))?;
        w.finish()
            .map_err(|err| SaveDatabaseError::FinishError(err))?;
        Ok(())
    }

    pub fn split_mut(&mut self) -> Result<(ArtworksMut, TagTranslationsMut, ImageInformationsMut), UnexpectValueType> {
        let artworks = self.get_or_put_object(Self::ARTWORKS_KEY)? as *mut JsonObject;
        let tag_translations = self.get_or_put_object(Self::TAG_TRANSLATIONS_KEY)? as *mut JsonObject;
        let image_informations = self.get_or_put_object(Self::IMAGE_INFORMATIONS_KEY)? as *mut JsonObject;
        let changed = &mut self.changed as *mut bool;
        unsafe { Ok((
            ArtworksMut { entry: artworks.as_mut().unwrap(), database_changed: changed.as_mut().unwrap() },
            TagTranslationsMut { entry: tag_translations.as_mut().unwrap(), database_changed: changed.as_mut().unwrap() },
            ImageInformationsMut { entry: image_informations.as_mut().unwrap(), database_changed: changed.as_mut().unwrap() },
        )) }
    }

    pub fn split(&self) -> Result<(Artworks, TagTranslations, ImageInformations), UnexpectValueType> {
        let artworks = self.get_object(Self::ARTWORKS_KEY)? as *const JsonObject;
        let tag_translations = self.get_object(Self::TAG_TRANSLATIONS_KEY)? as *const JsonObject;
        let image_informations = self.get_object(Self::IMAGE_INFORMATIONS_KEY)? as *const JsonObject;
        unsafe { Ok((
            Artworks { entry: artworks.as_ref().unwrap() },
            TagTranslations { entry: tag_translations.as_ref().unwrap() },
            ImageInformations { entry: image_informations.as_ref().unwrap() },
        )) }
    }

    fn get_or_put_object(&mut self, key: &str) -> Result<&mut JsonObject, UnexpectValueType> {
        self.entry.entry(key)
            .or_insert_with(|| {
                self.changed = true;
                JsonObject::new().into()
            })
            .as_object_mut()
            .ok_or_else(|| UnexpectValueType { expect: "object", path: key.to_string() })
    }

    fn get_object(&self, key: &str) -> Result<&JsonObject, UnexpectValueType> {
        self.entry.get(key)
            .and_then(|v| v.as_object())
            .ok_or_else(|| UnexpectValueType { expect: "object", path: key.to_string() })
    }
}


pub struct ArtworksMut<'a> {
    entry: &'a mut JsonObject,
    database_changed: &'a mut bool,
}
impl<'a> ArtworksMut<'a> {
    pub fn contains(&self, pid: &str) -> bool {
        self.entry.contains_key(pid)
    }

    pub fn update(&mut self, pid: &str, artwork: JsonObject) {
        self.entry.insert(pid.to_string(), artwork.into());
        *self.database_changed = true; // compare JsonObject is too complecate
    }
}

pub struct TagTranslationsMut<'a> {
    entry: &'a mut JsonObject,
    database_changed: &'a mut bool,
}
impl<'a> TagTranslationsMut<'a> {
    pub fn update(&mut self, tag: &str, tanslation: Option<&str>) {
        let trans = if let Some(t) = tanslation {
            t.to_string().into()
        } else {
            None::<()>.into()
        };
        match self.entry.insert(tag.to_string(), trans) {
            None => *self.database_changed = true,
            Some(old_trans) => {
                let is_the_same = match old_trans {
                    JsonValue::Null => tanslation.is_none(),
                    JsonValue::String(s) => tanslation.map_or(false, |t| s.eq(t)),
                    _ => false,
                };
                *self.database_changed |= !is_the_same;
            }
        }
    }
}

pub struct ImageInformationsMut<'a> {
    entry: &'a mut JsonObject,
    database_changed: &'a mut bool,
}
impl<'a> ImageInformationsMut<'a>  {
    pub fn contains(&self, pid: &str, file_name: &str) -> bool {
        self.entry.get(pid)
            .and_then(|imgs| imgs.as_array())
            .and_then(|v| {
                v.iter().find_map(|v| v.as_object()
                    .and_then(|o| o.get(Database::IMAGE_INFORMATION_FILE_NAME_KEY))
                    .and_then(|f| f.as_str())
                    .and_then(|f| if f.eq_ignore_ascii_case(file_name) { Some(()) } else { None })
                )
            })
            .is_some()
    }

    pub fn clear(&mut self) {
        if !self.entry.is_empty() {
            self.entry.clear();
            *self.database_changed = true;
        }
    }

    pub fn update(&mut self, pid: &str, file_name: &str, mut img_info: JsonObject) -> Result<(), UnexpectValueType> {
        img_info.insert(Database::IMAGE_INFORMATION_FILE_NAME_KEY.to_string(), file_name.into());
        let img_info = img_info.into();

        let v = self.entry.entry(pid)
            .or_insert_with(|| Vec::<JsonValue>::new().into())
            .as_array_mut()
            .ok_or(UnexpectValueType{
                expect: "array",
                path: [Database::IMAGE_INFORMATIONS_KEY, "/", pid].concat(),
            })?;
        let index = v.iter()
            .enumerate()
            .find_map(|(i, v)| {
                v.as_object()
                    .and_then(|o| o.get(Database::IMAGE_INFORMATION_FILE_NAME_KEY))
                    .and_then(|f| f.as_str())
                    .and_then(|f| if f.eq_ignore_ascii_case(file_name) { Some(i) } else { None })
            });
        match index {
            Some(i) => v[i] = img_info,
            None => v.push(img_info),
        }
        *self.database_changed = true;
        Ok(())
    }
}


pub struct Artworks<'a> {
    entry: &'a JsonObject,
}
impl<'a> Artworks<'a> {
    pub fn iter(&self) -> serde_json::map::Iter {
        self.entry.iter()
    }

    pub fn get(&self, pid: &str) -> Option<(&'a str, &'a JsonObject)> {
        self.entry.get_key_value(pid)
            .and_then(|(p, v)| v.as_object()
                .map(|o| (p as &str, o))
            )
    }
}

pub struct TagTranslations<'a> {
    entry: &'a JsonObject,
}
impl<'a> TagTranslations<'a> {
    pub fn iter(&self) -> serde_json::map::Iter {
        self.entry.iter()
    }
}

pub struct ImageInformations<'a> {
    entry: &'a JsonObject,
}
impl<'a> ImageInformations<'a> {
    pub fn iter(&self) -> serde_json::map::Iter {
        self.entry.iter()
    }

    pub fn len(&self) -> usize {
        self.entry.len()
    }

    pub fn get_pid(&self, pid: &str) -> Option<&'a JsonValue> {
        self.entry.get(pid)
    }

    pub fn get(&self, pid: &str, file_name: &str) -> Option<(usize, &'a JsonObject)> {
        self.entry.get(pid)
            .and_then(|v| v.as_array())
            .and_then(|a| a.iter().enumerate()
                .find_map(|(idx, v)| v.as_object()
                    .and_then(|obj| {
                        obj.get(Database::IMAGE_INFORMATION_FILE_NAME_KEY)
                            .and_then(|v| v.as_str())
                            .and_then(|s| if s.eq(file_name) { Some((idx, obj)) } else { None })
                    })
                )
            )
    }
}
