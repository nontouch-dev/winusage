//! Claude Code: `~/.claude/.credentials.json` + api.anthropic.com usage.

use crate::usage::{self, FetchError, Usage};

pub fn fetch() -> Result<Usage, FetchError> {
    let token = crate::credentials::valid_token()?;
    usage::fetch(&token)
}
