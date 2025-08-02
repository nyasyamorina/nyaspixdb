use std::time::Duration;

use crate::{
    errors::{
        UnexpectArg,
        ExecError,
    },
    search::{
        self,
        Config as SearchConfig,
        artwork::{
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
        },
    },
    update::{
        self,
        Config as UpdateConfig,
        UpdateStrategy,
    },
};


const DEFAULT_DATABASE: &str = "pixdb.json.zip";
const DEFAULT_SEARCH_OUTPUT: &str = "search-result.json";


pub struct Noop {
    pub help: bool,
}
impl Default for Noop {
    fn default() -> Self {
        return Noop {
            help: false,
        };
    }
}
impl Noop {
    fn parse_args(&mut self, args: &[String]) -> Result<(), UnexpectArg> {
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if is_arg_with_short(arg, "help") {
                self.help = true;
            } else {
                return Err(UnexpectArg(arg.clone()));
            }
        }
        Ok(())
    }

    fn exec(self) -> Result<(), ExecError> {
        if self.help {
            Self::print_help();
            return Ok(());
        }
        Ok(())
    }

    fn print_help() {
        println!(r#"nyas pixiv database engine

Usage: nyaspixdb [COMMAND]
       nyaspixdb [OPTS]

Options:
  -h, --help    Print this help

Commands:
    update      Update database
    search      Search artwork

WARN: input database zip file must has deflate as compression method.

NOTE: set env var "RUST_LOG" to "info" can show logging."#);
    }
}

pub struct Update {
    pub help: bool,
    pub pixiv: Option<String>,
    pub database: Option<String>,
    pub output: Option<String>,
    pub timeout: u32,
    pub retries: u32,
    pub update_artworks: UpdateStrategy,
    pub update_images: UpdateStrategy,
}
impl Default for Update {
    fn default() -> Self {
        return Update {
            help: false,
            pixiv: None,
            database: None,
            output: None,
            timeout: 30,
            retries: 4,
            update_artworks: UpdateStrategy::New,
            update_images: UpdateStrategy::New,
        };
    }
}
impl Update {
    fn parse_args(&mut self, args: &[String]) -> Result<(), UnexpectArg> {
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if is_arg_with_short(&arg, "help") {
                self.help = true;
            } else if is_arg_with_short(arg, "pixiv") {
                self.pixiv = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "database") {
                self.database = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "output"){
                self.output = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "timeout") {
                let s = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.timeout = s.parse().map_err(|_|  UnexpectArg(s.clone()))?;
            } else if is_arg_with_short(arg, "retries") {
                let s = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.retries = s.parse().map_err(|_|  UnexpectArg(s.clone()))?;
            } else if is_arg(arg, "update-artworks") {
                let s = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.update_artworks =UpdateStrategy::from_arg(s).ok_or_else(||  UnexpectArg(arg.clone()))?;
            } else if is_arg(arg, "update-images") {
                let s = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.update_images =UpdateStrategy::from_arg(s).ok_or_else(||  UnexpectArg(arg.clone()))?
            } else {
                return Err(UnexpectArg(arg.clone()));
            }
        }
        Ok(())
    }

    fn exec(self) -> Result<(), ExecError> {
        if self.help {
            Self::print_help();
            return Ok(());
        }
        let config = self.get_config()?;
        update::exec(config)
    }

    fn get_config(self) -> Result<UpdateConfig, ExecError> {
        let database = self.database.unwrap_or_else(|| DEFAULT_DATABASE.to_string());
        Ok(UpdateConfig {
            pixiv: get_pixiv(self.pixiv).ok_or_else(|| {
                error!("pixiv folder must be specified by `-p` argument or \"pixiv\" in env vars");
                ExecError {}
            })?,
            output: self.output.unwrap_or(database.clone()),
            database,
            timeout: Duration::from_secs(self.timeout as u64),
            retries: self.retries,
            update_artworks: self.update_artworks,
            update_images: self.update_images,
        })
    }

    fn print_help() {
        println!(r#"Upate database for given pixiv folder

Usage: nyaspixdb update [ARGS] [OPTS]

Arguments:
  -h, --help                Print this help
  -p, --pixiv <path>        Path to pixiv folder, look for "pixiv" in env vars if not set
  -d, --database <path>     Path to input database (default: "pixdb.json.zip")
  -o, --output <path>       Path to output database, save to input database if not set,
                            create if not exist.
  -t, --timeout <int>       Retry if timeout is reached (sec, default: 30)
  -r, --retries <int>       Stop the update if the maximum retries is reached (default: 4)

Options:
  --update-artworks <y/n/f>     Update artwork from pixiv server (default: y)*
  --update-images <y/n/f>       Update image information from image files (default: y)*

*: The `f` option forces an update of all, including existing.
WARN: this may remove existing artwork info if the artwork was deleted on pixiv server."#);
    }
}

pub struct Search {
    pub help: bool,
    pub database: Option<String>,
    pub output: Option<String>,
    pub continue_from: Option<String>,
    pub pixiv: Option<String>,
    pub image_output: Option<String>,

    pub pid: Option<u32>,
    pub title: Option<RegexChecker>,
    pub user_id: Option<UserIdChecker>,
    pub user: Option<RegexChecker>,
    pub likes: Option<LikesChecker>,
    pub date: Option<DateChecker>,
    pub description: Option<RegexChecker>,
    pub tags: TagsChecker,

    pub bright: Option<BrightnessChecker>,
    pub dimension: Option<DimensionChecker>,
    pub aspect_ratio: Option<AspectRatioChecker>,
}
impl Default for Search {
    fn default() -> Self {
        return Search {
            help: false,
            database: None,
            output: None,
            continue_from: None,
            pixiv: None,
            image_output: None,

            pid: None,
            title: None,
            user_id: None,
            user: None,
            likes: None,
            date: None,
            description: None,
            tags: TagsChecker::new(),

            bright: None,
            dimension: None,
            aspect_ratio: None,
        };
    }
}
impl Search {
    fn parse_args(&mut self, args: &[String]) -> Result<(), UnexpectArg> {
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if is_arg_with_short(arg, "help") {
                self.help = true;
            } else if is_arg_with_short(arg, "database") {
                self.database = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "output") {
                self.output = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "continue") {
                self.continue_from = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "pixiv") {
                self.pixiv = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "image-output") {
                self.image_output = iter.next().map(|s| s.clone());
            } else if is_arg(arg, "pid") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.pid = Some(arg.parse().map_err(|_| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "title") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.title = Some(RegexChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "userid") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.user_id = Some(UserIdChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "user") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.user = Some(RegexChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "likes") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.likes = Some(LikesChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "date") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.date = Some(DateChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "description") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.description = Some(RegexChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "tag") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.tags.add(arg).ok_or_else(|| UnexpectArg(arg.clone()))?;
            } else if is_arg(arg, "bright") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.bright = Some(BrightnessChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "dimension") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.dimension = Some(DimensionChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else if is_arg(arg, "aspect-ratio") {
                let arg = iter.next().ok_or_else(|| UnexpectArg(arg.clone()))?;
                self.aspect_ratio = Some(AspectRatioChecker::parse(&arg).ok_or_else(|| UnexpectArg(arg.clone()))?);
            } else {
                return Err(UnexpectArg(arg.clone()));
            }
        }
        Ok(())
    }

    fn exec(self) -> Result<(), ExecError> {
        if self.help {
            Self::print_help();
            return Ok(());
        }
        let config = self.get_config()?;
        search::exec(config)
    }

    fn get_config(self) -> Result<SearchConfig, ExecError> {
        Ok(SearchConfig {
            database: self.database.unwrap_or_else(|| DEFAULT_DATABASE.to_string()),
            output: self.output.unwrap_or_else(|| DEFAULT_SEARCH_OUTPUT.to_string()),
            continue_from: self.continue_from,
            pixiv_and_output: match self.image_output {
                Some(o) => {
                    match get_pixiv(self.pixiv) {
                        Some(p) => Some((p, o)),
                        None => {
                            error!("coping images needs to specify pixiv folder by `-p` argument or \"pixiv\" in env vars");
                            return Err(ExecError {});
                        }
                    }
                },
                None => None,
            },

            pid: self.pid,
            title: self.title.unwrap_or_default(),
            user_id: self.user_id.unwrap_or_default(),
            user: self.user.unwrap_or_default(),
            likes: self.likes.unwrap_or_default(),
            date: self.date.unwrap_or_default(),
            description: self.description.unwrap_or_default(),
            tags: self.tags,

            bright: self.bright.unwrap_or_default(),
            dimension: self.dimension.unwrap_or_default(),
            aspect_ratio: self.aspect_ratio.unwrap_or_default(),
        })
    }

    fn print_help() {
        println!(r#"Search database for given pixiv folder

Usage: nyaspixdb search [ARGS] [OPTS]

Arguments:
  -h, --help                    Print this help
  -d, --database <path>         Path to input database (default: "pixdb.json.zip")
  -o, --output <path>           Path to output json (default: "search-result.json")
  -c, --continue <path>         Path to search output, continue from the last search if set
  -p, --pixiv <path>            Path to pixiv folder, look for "pixiv" in env vars if not set,
                                only necessary if `--image-output` is set.
  -i, --image-output <path>     Path to images copy output folder, no image copy if not set

  WARN: if `--image-output` is set, and no search options are provided or not continue from the
  last search, then the entire pixiv folder will be copied.

Artwork search options:
  --pid <int>                   Search by the *exact* pid, other artwork search options will be
                                ignored if set.
  --title <regex>               Search artwork title by regex
  --userid <int>                Search by the *exact* creator user id, the `--user` option will be
                                ignored if set.
  --user <regex>                Search creator user name or account by regex
  --likes <CL>                  Likes search, see explanation below
  --date <CYYYY-MM-DD...>       Date search, see explanation below
  --description <regex>         Search artwork description by regex
  --tag <regex> ...             Search tag by regex, there can be multiple this options, each one
                                must match a different tag.

Image search options:
  --bright <[CB][,[CB;P]]>          Brightness search, see explanation below
  --dimension <[CW],[CH]>           Dimension search, see explanation below
  --aspect-ratio <[W:H]..[W:H]>     Aspect ratio search, see explanation below

Likes search `--likes` search:
  The search string consists a '>' or '<', then followed by a non-negative integer.

  <CL> symbols:
    C: a '>' or '<', indicates bigger or smaller,
    L: non-negative integer, indicates the threshold of the like count.

  Examples:
    ">5000" means selects artworks that has more than 5000 likes,
    "<20000" means selects artworks that has less than 20000 likes.

Date search `--likes` explain:
  The search string consists a '>' or '<', then followed by a date time string. this search will
  check both create time and upload time, one of them passes then the artwork passes.

  <CYYYY-MM-DD...> symbols:
    C: a '>' or '<', indicates after or before,
    "YYYY-MM-DD..": the date time string, the most commonly used format is ISO-8601

  Examples:
    ">2017-09-10T08:00:00": selects artworks that created or uploaded after 2017-09-10T08:00:00
    (local time),
    "<2022-02-22T22:22:22Z": selects artworks that created or uploaded before 2022-02-22T22:22:22
    (utc time)

Brightness search `--bright` explain:
  The search string consists of two parts: "Average" and "Proportion". At least one of them must be
  provided, and connecte them by a ',' when both are provided.

  <[CB][,[CB;P]]> symbols:
    C: a '>' or '<', indicates brighter or darker,
    B: integer between 0 to 100, indicates the threshold brightness,
    P: integer between 0 to 100, indicates the threshold proportion precentage.

  The "Average" part [CB] selects images that brighter or darker than the given threshold.
  The "Proportion" part [CB;P] selects images that is at least P% area is brighter or darker than
  the given threshold.

  Examples: 
    ">75" means selects images that the average brightness is brighter than 75,
    ">75;40" means selects images that more than 40% area is brighter than 75,
    "<50,>30;50" means selects images that the average brightness is darker than 50, and more than
    50% area is brighter than 30.

Dimension search `--dimension` explain:
  The search string consists of two identical parts, the first is for width, and the second is for
  height, each part can be empty to ignore corresponding side, and connecte them by a ','.
  See also: `--aspect-ratio`

  <[CW],[CH]> symbols:
    C: a '>' or '<', indicates larger or smaller,
    W: non-negative integer, indicates the threshold of the width.
    H: non-negative integer, indicates the threshold of the height.

  Examples:
    "<600," means select images that the width is smaller than 600 pix,
    ",>900" means select images that the height is lager than 900 pix,
    ">450,<800" means select images that this width is larger than 450 pix, and the height is 
    smaller than 800 pix.

Aspect ratio search `--aspect-ratio` explain:
  The search string consists of a lower bound and a upper bound, each of them can be a ratio or
  empty, and connecte them by "..". A ratio is two integers be connected with a ':', indicate the
  width divided by the height.

  <[W:H]..[W:H]> symbols:
    W: non-negative integer, indicates the width.
    H: non-negative integer, indicates the height.

  Examples:
    "4:3.." means selected images that wider than 4:3 ratio,
    "..21:9" means selected images that shorter than 21:9 ratio,
    "9:16..16:9" means selected images that the aspect ratio sit between 9:16 to 16:9
"#);
    }
}


pub enum Command {
    Noop(Noop),
    Update(Update),
    Search(Search),
}
impl Command {
    pub fn parse(args: std::env::Args) -> Result<Self, UnexpectArg> {
        let args = args.collect::<Vec<_>>();
        Self::parse_args(&args[1..])
    }

    fn parse_args(args: &[String]) -> Result<Self, UnexpectArg> {
        if args.len() > 0 {
            if args[0].eq_ignore_ascii_case("update") {
                let mut update = Update::default();
                update.parse_args(&args[1..])?;
                return Ok(Self::Update(update));
            } else if args[0].eq_ignore_ascii_case("search") {
                let mut search = Search::default();
                search.parse_args(&args[1..])?;
                return Ok(Self::Search(search));
            }
        }
        let mut noop = Noop::default();
        noop.parse_args(&args)?;
        Ok(Self::Noop(noop))
    }

    pub fn exec(self) -> Result<(), ExecError> {
        match self {
            Command::Noop(noop) => noop.exec(),
            Command::Update(update) => update.exec(),
            Command::Search(search) => search.exec(),
        }
    }
}


/// for given `name` = "xyyy", check `args == "-x" || args == "--xyyy"`
fn is_arg_with_short(arg: &str, name: &str) -> bool {
    let x = match name.chars().next() {
        None => return false, // `name` should not be empty
        Some(x) => x,
    };

    let mut iter = arg.chars();
    if let Some(c) = iter.next() {
        if c == '-' {
            if let Some(c) = iter.next() {
                if c == '-' {
                    return iter.as_str().eq_ignore_ascii_case(name);
                } else if c.eq_ignore_ascii_case(&x) {
                    return iter.next().is_none();
                }
            }
        }
    }
    false
}

/// for given `name` = "xyyy", check `args == "--xyyy"`
fn is_arg(arg: &str, name: &str) -> bool {
    if arg.starts_with("--") {
        if arg.find(name) == Some(2) {
            return true;
        }
    }
    false
}

fn get_pixiv(may_pixiv: Option<String>) -> Option<String> {
    may_pixiv.or_else(|| match std::env::var("pixiv") {
        Ok(s) => Some(s),
        Err(e) => {
            if let std::env::VarError::NotUnicode(_) = e {
                warn!("found \"pixiv\" in env vars, but it did not contain valid unicode data")
            }
            None
        }
    })
}
