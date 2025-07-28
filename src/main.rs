mod errors;
mod database;
mod update;
mod search;
mod commands;

use crate::errors::ExecError;
use crate::commands::Command;
#[macro_use] extern crate log;


fn main() -> Result<(), ExecError> {
    pretty_env_logger::init();
    let command = Command::parse(std::env::args())
        .map_err(|e| {
            error!("unexpect arg: \"{}\"", e.0);
            ExecError {}
        })?;
    command.exec()
}
