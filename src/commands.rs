use std::time::Duration;

use crate::errors::{
    UnexpectArg,
    ExecError,
};
use crate::update::{
    self,
    Config as UpdateConfig,
    UpdateStrategy,
};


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
       nyaspixdb [OPTIONS]

Options:
  -h, --help    Print this help

Commands:
    update      Update database
    search      Search artwork
        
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
        let database = self.database.unwrap_or_else(|| "pixdb.json.zip".to_string());
        Ok(UpdateConfig {
            pixiv: match self.pixiv {
                Some(p) => p,
                None => std::env::var("pixiv").map_err(|err| {
                    match err {
                        std::env::VarError::NotPresent => error!(
                            "Pixiv folder must be specified by `-p` argument or \"pixiv\" in environment variables"
                        ),
                        std::env::VarError::NotUnicode(_) => error!(
                            "\"pixiv\" in environment variables must be encoded in unicode"
                        ),
                    }
                    ExecError {}
                })?
            },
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

Usage: nyaspixdb update [ARGS]

Arguments:
  -h, --help                        Print this help
  -p, --pixiv <path>                Path to pixiv folder, look for "pixiv" in env vars if not set
  -d, --database <path>             Path to input database (default: "pixdb.json.zip")
  -o, --output <path>               Path to output database, save to input database if not set,
                                    create if not exist.
  -t, --timeout <int>               Retry if timeout is reached (sec, default: 30)
  -r, --retries <int>               Stop the update if the maximum retries is reached (default: 4)
      --update-artworks <y/n/f>     Update artwork from pixiv server (default: y)*
      --update-images <y/n/f>       Update image information from image file (default: y)*

*: The `f` option forces an update of all, including existing. 
WARN: this may remove existing artwork info if the artwork was deleted on pixiv server."#);
    }
}

pub struct Search {
    pub help: bool,
    pub pixiv: Option<String>,
    pub database: Option<String>,
    // TODO:
}
impl Default for Search {
    fn default() -> Self {
        return Search {
            help: false,
            pixiv: None,
            database: None,
            // TODO:
        };
    }
}
impl Search {
    fn parse_args(&mut self, args: &[String]) -> Result<(), UnexpectArg> {
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if is_arg_with_short(arg, "help") {
                self.help = true;
            } else if is_arg_with_short(arg, "pixiv") {
                self.pixiv = iter.next().map(|s| s.clone());
            } else if is_arg_with_short(arg, "database") {
                self.database = iter.next().map(|s| s.clone());
            } else {
                return Err(UnexpectArg(arg.clone()));
            }
        }
        Ok(())
    }

    fn exec(self) -> Result<(), ExecError> {
        Ok(())
        // TODO:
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
