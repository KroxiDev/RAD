pub const VERSION: u8 = 1;
pub const CLI_VERSION: u8 = 1;
pub const MAX_PAGE_BYTES: usize = 48 * 1024;
pub const IDLE_TIMEOUT_MS: u64 = 60_000;
pub const MAX_BUTTON_ACTIONS: usize = 20;
pub const MAX_WAIT_MS: u64 = 600_000;
mod request;
mod strict;
pub use request::*;
mod views;
pub use views::*;
mod notice;
pub use notice::*;
mod error;
pub use error::*;
mod runtime_log;
pub use runtime_log::*;

pub mod response;
mod response_data;
pub use response::{Error, Outcome, Response, Status};
pub use response_data::*;

mod text_style;
pub use text_style::{RETURN_NAME, ResolvedText, TextStyle};
