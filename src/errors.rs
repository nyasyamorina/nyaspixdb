use std::fmt;

#[derive(Debug)]
pub struct UnexpectArg(pub String);

/// unrecoverable error
#[derive(Debug)]
pub struct ExecError {}

#[derive(Debug)]
pub enum LoadDatabaseError {
    FileError(std::io::Error),
    JsonError(serde_json::Error),
}

#[derive(Debug)]
pub enum SaveDatabaseError {
    FileError(std::io::Error),
    JsonError(serde_json::Error),
    FinishError(std::io::Error),
}

#[derive(Debug)]
pub struct UnexpectValueType{
    pub expect: &'static str,
    pub path: String,
}
impl fmt::Display for UnexpectValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expect {} for \"{}\"", self.expect, self.path)
    }
}
