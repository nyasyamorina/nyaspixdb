mod errors;
mod database;
mod update;
mod search;
mod commands;

use crate::errors::UnexpectArg;
use crate::commands::Command;
#[macro_use] extern crate log;


fn main() {
    pretty_env_logger::init();
    let command = match Command::parse(std::env::args()) {
        Ok(c) => c,
        Err(UnexpectArg(a)) => {
            error!("unexpect arg: \"{}\"", a);
            return;
        },
    };
    command.exec().unwrap();
}
