//! The CLI's output boundary.
//!
//! The spike's binary is the only place allowed to touch a real stream. Every
//! subcommand writes through [`Reporter`], so `print_stdout` and `print_stderr`
//! stay denied everywhere and a test can capture output instead of scraping a
//! terminal. This mirrors the root CLI's port-and-adapter shape.

use std::io::Write;

/// Where a subcommand's output goes.
pub struct Reporter<Out: Write, Err: Write> {
    out: Out,
    err: Err,
}

impl<Out: Write, Err: Write> Reporter<Out, Err> {
    /// Construct a reporter over the two streams.
    pub const fn new(out: Out, err: Err) -> Self { Self { out, err } }

    /// Write one line to standard output.
    ///
    /// A failed write is deliberately discarded: a closed pipe is the
    /// reader's choice, and panicking on it would turn `rewrite-spike
    /// backends | head -1` into a crash.
    pub fn line(&mut self, text: &str) { drop(writeln!(self.out, "{text}")); }

    /// Write text to standard output without a trailing newline.
    pub fn text(&mut self, text: &str) { drop(write!(self.out, "{text}")); }

    /// Write one line to standard error.
    pub fn error(&mut self, text: &str) { drop(writeln!(self.err, "{text}")); }

    /// Write text to standard error without a trailing newline.
    pub fn error_text(&mut self, text: &str) { drop(write!(self.err, "{text}")); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_to_their_stream_with_a_newline() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        {
            let mut reporter = Reporter::new(&mut out, &mut err);
            reporter.line("hello");
            reporter.error("oops");
        }
        assert_eq!(out, b"hello\n", "a line must end with a newline");
        assert_eq!(err, b"oops\n", "an error line must end with a newline");
    }

    #[test]
    fn text_goes_to_its_stream_without_a_newline() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        {
            let mut reporter = Reporter::new(&mut out, &mut err);
            reporter.text("a");
            reporter.error_text("b");
        }
        assert_eq!(out, b"a", "text must not gain a newline");
        assert_eq!(err, b"b", "error text must not gain a newline");
    }
}
