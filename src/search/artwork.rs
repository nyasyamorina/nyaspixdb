use std::collections::{HashMap, HashSet};

use reqwest::StatusCode;
use regex::Regex;
use chrono::prelude::*;
use serde_json::Value as JsonValue;

use crate::{
    database::{
        Database,
        JsonObject,
        TagTranslations,
    },
    search::common::{
        Comparesion,
        ThresholdChecker,
    },
};


pub struct RegexChecker {
    r: Regex,
}
impl RegexChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        Some(Self { r: Regex::new(arg).ok()? })
    }

    pub fn empty() -> Self {
        Self { r: Regex::new("").unwrap() }
    }

    pub fn reduce(&mut self) -> bool {
        // TODO: this should check the regex can match any string
        !self.r.is_match("")
    }

    pub fn check(&self, s: &str) -> bool {
        self.r.is_match(s)
    }
}
impl Default for RegexChecker {
    fn default() -> Self {
        Self::empty()
    }
}

pub struct UserIdChecker {
    user_id: u32,
}
impl UserIdChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        arg.parse().map(|u| Self { user_id: u }).ok()
    }

    pub fn empty() -> Self {
        Self { user_id: 0 }
    }

    pub fn reduce(&mut self) -> bool {
        self.user_id != 0
    }

    pub fn check(&self, user_id: &str) -> Option<bool> {
        user_id.parse().map(|id: u32| id == self.user_id).ok()
    }
}
impl Default for UserIdChecker {
    fn default() -> Self {
        Self::empty()
    }
}

pub struct LikesChecker {
    checker: ThresholdChecker,
}
impl LikesChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        ThresholdChecker::parse(arg).map(|c| Self { checker: c })
    }

    pub fn empty() -> Self {
        Self { checker: ThresholdChecker::empty() }
    }

    fn is_unpassable(&self) -> bool {
        self.checker.is_unpassable()
    }

    fn reduce(&mut self) -> bool {
        !self.checker.is_empty()
    }

    fn check(&self, likes: u32) -> bool {
        self.checker.check(likes)
    }
}
impl Default for LikesChecker {
    fn default() -> Self {
        Self::empty()
    }
}

pub struct DateChecker {
    comp: Comparesion,
    threshold: DateTime<Utc>,
}
impl DateChecker {
    pub fn parse(arg: &str) -> Option<Self> {
        let mut iter = arg.as_bytes().iter();
        let comp = Comparesion::parse(*iter.next()?)?;
        let datetime_str = str::from_utf8(iter.as_slice()).ok()?;
        let threshold = Self::try_parse_date_time(datetime_str)
            .or_else(|| {
                let reformated = Self::reformat_date_without_time(datetime_str);
                warn!("failed to parse data time, try to parse \"{}\"", reformated);
                Self::try_parse_date_time(&reformated)
            })?;
        Some(Self { comp, threshold: threshold.into() })
    }

    fn reformat_date_without_time(arg: &str /* YYYY-MM-DD... */) -> String {
        let zone_idx = arg.find('+')
            .or_else(|| arg.find('Z'))
            .or_else(|| arg.rfind('-')
                .and_then(|i| if i < 10 { None } else { Some(i) })
            )
            .unwrap_or(arg.len());
        let (date, zone) = arg.split_at(zone_idx);
        [date, "T00:00:00", zone].concat()
    }

    fn try_parse_date_time(arg: &str) -> Option<DateTime<Local>> {
        match arg.parse::<DateTime<Local>>().ok() {
            None => {
                debug!("failed to parse to DateTime<Local>");
                match arg.parse::<NaiveDateTime>().ok() {
                    None => {
                        debug!("fail to parse to NaiveDateTime");
                        None
                    },
                    Some(dt) => Some(Local.from_local_datetime(&dt).unwrap()),
                }
            },
            Some(dt) => Some(dt),
        }
    }

    pub fn empty() -> Self {
        let pixiv_starting_time = Utc.with_ymd_and_hms(2007, 9, 10, 0, 0, 0).unwrap();
        Self { comp: Comparesion::Bigger, threshold: pixiv_starting_time }
    }

    fn reduce(&mut self, now: DateTime<Utc>) -> bool {
        let pixiv_starting_time = Utc.with_ymd_and_hms(2007, 9, 10, 0, 0, 0).unwrap();
        match self.comp {
            Comparesion::Bigger => self.threshold > pixiv_starting_time,
            Comparesion::Smaller => self.threshold < now,
        }
    }

    fn is_unpassable(&self, now: DateTime<Utc>) -> bool {
        let pixiv_starting_time = Utc.with_ymd_and_hms(2007, 9, 10, 0, 0, 0).unwrap();
        match self.comp {
            Comparesion::Bigger => self.threshold >= now,
            Comparesion::Smaller => self.threshold <= pixiv_starting_time,
        }
    }

    fn check(&self, date: DateTime<Utc>) -> bool {
        match self.comp {
            Comparesion::Bigger => date >= self.threshold,
            Comparesion::Smaller => date <= self.threshold,
        }
    }
}
impl Default for DateChecker {
    fn default() -> Self {
        Self::empty()
    }
}

pub struct TagsChecker {
    rs: Vec<RegexChecker>,
    matched: HashMap<String, HashSet<usize>>,
    match_histroy: Vec<bool>,
    match_count: usize,
}
impl TagsChecker {
    pub fn new() -> Self {
        Self { rs: Vec::new(), matched: HashMap::new(), match_histroy: Vec::new(), match_count: 0 }
    }

    pub fn add(&mut self, arg: &str) -> Option<()> {
        self.rs.push(RegexChecker::parse(arg)?);
        Some(())
    }

    fn reduce(&mut self) -> bool {
        for idx in (0..self.rs.len()).into_iter().rev() {
            if !self.rs[idx].reduce() {
                self.rs.swap_remove(idx);
            }
        }
        !self.rs.is_empty()
    }

    fn add_tag(&mut self, be_checked: &str, tag: &str) -> bool {
        let matched_idxs: HashSet<_> = self.rs.iter()
            .enumerate()
            .filter_map(|(idx, r)| {
                if r.check(be_checked) { Some(idx) } else { None }
            })
            .collect();
        let matched = !matched_idxs.is_empty();
        self.matched.entry(tag.to_string())
            .or_insert(HashSet::new())
            .extend(matched_idxs);
        matched
    }

    fn check_tag_trans(&mut self, tag: &str, trans: &str) -> bool {
        self.add_tag(tag, tag) | self.add_tag(trans, tag)
    }

    fn clear_history(&mut self) {
        self.match_histroy.clear();
        self.match_histroy.resize(self.rs.len(), false);
        self.match_count = 0;
    }

    fn check_tag(&mut self, tag: &str) -> bool {
        let matched_idxs = match self.matched.get(tag) {
            Some(i) => i,
            None => {
                self.add_tag(tag, tag);
                self.matched.get(tag).unwrap()
            },
        };
        if matched_idxs.is_empty() {
            false
        } else {
            for idx in matched_idxs {
                self.match_histroy[*idx] = true;
            }
            self.match_count += 1;
            true
        }
    }

    fn check(&self) -> bool {
        self.match_count >= self.rs.len() && self.match_histroy.iter().all(|b| *b)
    }
}


pub struct ArtworkChecker {
    missing_key_default: bool,
    now: DateTime<Utc>,
    title: Option<RegexChecker>,
    user_id: Option<UserIdChecker>,
    user: Option<RegexChecker>,
    likes: Option<LikesChecker>,
    date: Option<DateChecker>,
    description: Option<RegexChecker>,
    tags: Option<TagsChecker>,
}
impl ArtworkChecker {
    pub fn new(
        missing_key_default: bool,
        mut title: RegexChecker,
        mut user_id: UserIdChecker,
        mut user: RegexChecker,
        mut likes: LikesChecker,
        mut date: DateChecker,
        mut description: RegexChecker,
        mut tags: TagsChecker,
    ) -> Self {
        let now = Utc::now();
        let tt = title.reduce();
        let i = user_id.reduce();
        let u = user.reduce();
        let l = likes.reduce();
        let dt = date.reduce(now);
        let ds = description.reduce();
        let ts = tags.reduce();
        Self {
            missing_key_default,
            now,
            title: if tt { Some(title) } else { None },
            user_id: if i { Some(user_id) } else { None },
            user: if u { Some(user) } else { None },
            likes: if l { Some(likes) } else { None },
            date: if dt { Some(date) } else { None },
            description: if ds { Some(description) } else { None },
            tags: if ts { Some(tags) } else { None },
        }
    }

    pub fn is_unpassable(&self) -> bool {
        if let Some(l) = self.likes.as_ref() {
            if l.is_unpassable() {
                return true;
            }
        }
        if let Some(d) = self.date.as_ref() {
            if d.is_unpassable(self.now) {
                return true;
            }
        }
        false
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_none()
        && self.user_id.is_none()
        && self.user.is_none()
        && self.likes.is_none()
        && self.date.is_none()
        && self.description.is_none()
        && self.tags.is_none()
    }

    pub fn process_tag_translations<'a>(&mut self, tag_translations: &TagTranslations<'a>) {
        if let Some(tc) = self.tags.as_mut() {
            for (tag, may_trans) in tag_translations.iter() {
                match may_trans {
                    JsonValue::Null => {},
                    JsonValue::String(trans) => _ = tc.check_tag_trans(tag, trans),
                    _ => warn!(
                        "{}, expect string or null for \"{}/{}\"",
                        Database::INVALID_FORMAT,
                        Database::TAG_TRANSLATIONS_KEY,
                        tag,
                    ),
                }
            }
        }
    }

    pub fn check(&mut self, pid: &str, artwork: &JsonObject) -> bool {
        if is_404(artwork) {
            return self.missing_key_default;
        }
        self.check_user_id(pid, artwork)
        && self.check_by_regex(self.title.as_ref(), artwork, pid, Database::ARTWORK_TITLE_KEY)
        && (
            self.check_by_regex(self.user.as_ref(), artwork, pid, Database::ARTWORK_USER_ACCOUNT_KEY)
            || self.check_by_regex(self.user.as_ref(), artwork, pid, Database::ARTWORK_USER_NAME_KEY)
        )
        && self.check_likes(pid, artwork)
        && self.check_date(pid, artwork)
        && self.check_by_regex(self.description.as_ref(), artwork, pid, Database::ARTWORK_DESCRIPTION_KEY)
        && self.check_tags(pid, artwork)
    }

    fn check_user_id(&self, pid: &str, artwork: &JsonObject) -> bool {
        match self.user_id.as_ref() {
            None => true,
            Some(c) => {
                if let Some(s) = artwork.get(Database::ARTWORK_USER_ID_KEY).and_then(|v| v.as_str()) {
                    if let Some(b) = c.check(s) {
                        return b;
                    }
                }
                warn!(
                    "{}: expect string of integer for \"{}/{}/{}\"",
                    Database::INVALID_FORMAT,
                    Database::ARTWORKS_KEY,
                    pid,
                    Database::ARTWORK_USER_ID_KEY,
                );
                self.missing_key_default
            },
        }
    }

    fn check_likes(&self, pid: &str, artwork: &JsonObject) -> bool {
        match self.likes.as_ref() {
            None => true,
            Some(c) => {
                match artwork.get(Database::ARTWORK_LIKES_KEY).and_then(|v| v.as_u64()) {
                    Some(l) => c.check(l as u32),
                    None => {
                        warn!(
                            "{}, expect number for \"{}/{}/{}\"",
                            Database::INVALID_FORMAT,
                            Database::ARTWORKS_KEY,
                            pid,
                            Database::ARTWORK_LIKES_KEY,
                        );
                        self.missing_key_default
                    },
                }
            },
        }
    }

    fn check_date(&self, pid: &str, artwork: &JsonObject) -> bool {
        match self.date.as_ref() {
            None => true,
            Some(dc) => {
                self.check_date_once(dc, artwork, pid, Database::ARTWORK_CRAETE_DATE_KEY)
                || self.check_date_once(dc, artwork, pid, Database::ARTWORK_UPLOAD_DATE_KEY)
                || self.missing_key_default
            },
        }
    }

    fn check_tags(&mut self, pid: &str, artwork: &JsonObject) -> bool {
        match self.tags.as_mut() {
            None => true,
            Some(tc) => {
                match artwork.get(Database::ARTWORK_TAGS_KEY).and_then(|v| v.as_array()) {
                    None => {
                        warn!(
                            "{}, expect array for \"{}/{}/{}\"",
                            Database::INVALID_FORMAT,
                            Database::ARTWORKS_KEY,
                            pid,
                            Database::ARTWORK_TAGS_KEY,
                        );
                        self.missing_key_default
                    },
                    Some(tags) => {
                        tc.clear_history();
                        for (idx, may_tag) in tags.iter().enumerate() {
                            if let JsonValue::String(tag) = may_tag {
                                tc.check_tag(tag);
                            } else {
                                warn!(
                                    "{}, expect string for \"{}/{}/{}/[{}]\"",
                                    Database::INVALID_FORMAT,
                                    Database::ARTWORKS_KEY,
                                    pid,
                                    Database::ARTWORK_TAGS_KEY,
                                    idx,
                                );
                            }
                        }
                        tc.check()
                    }
                }
            },
        }
    }

    fn check_by_regex(&self, r: Option<&RegexChecker>, artwork: &JsonObject, pid: &str, key: &str) -> bool {
        match r {
            None => true,
            Some(u) => {
                match artwork.get(key).and_then(|v| v.as_str()) {
                    Some(s) => u.check(s),
                    None => {
                        warn!(
                            "{}, expect string for \"{}/{}/{}\"",
                            Database::INVALID_FORMAT,
                            Database::ARTWORKS_KEY,
                            pid,
                            key,
                        );
                        self.missing_key_default
                    },
                }
            },
        }
    }

    fn check_date_once(&self, dc: &DateChecker, artwork: &JsonObject, pid: &str, key: &str) -> bool {
        match artwork.get(key).and_then(|v| v.as_str()) {
            None => warn!(
                "{}, expect string for \"{}/{}/{}\"",
                Database::INVALID_FORMAT,
                Database::ARTWORKS_KEY,
                pid,
                key,
            ),
            Some(s) => match s.parse() {
                Err(_) => warn!(
                    "failed to parse date time string from \"{}/{}/{}\" in database json",
                    Database::ARTWORKS_KEY,
                    pid,
                    key,
                ),
                Ok(d) => if dc.check(d) {
                    return true;
                }
            },
        }
        false
    }
}


fn is_404(obj: &JsonObject) -> bool {
    obj.get(Database::ARTWORK_ERROR_KEY)
        .and_then(|v| v.as_str())
        .map(|s| s.eq(StatusCode::NOT_FOUND.as_str()))
        .unwrap_or(false)
}
