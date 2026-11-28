//! Localized command parsing, routing, and process-facing command execution.

pub mod check;
pub mod dispatch;
pub mod exit;
mod forwarding;

mod parser;
mod runner;

pub use parser::{Cli, Command, diagnostic_settings};
pub use runner::{CommandStreams, run_from};
