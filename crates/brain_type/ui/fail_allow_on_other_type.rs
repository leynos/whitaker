//! The lint level is resolved at the subject's own declaration (VP-E).
//!
//! `Silenced` carries `#[allow(brain_type)]`, so only `Reported` warns. The
//! annotation is an observation device here, not the supported suppression
//! mechanism: ADR 0015 gives that role to `excluded_crates` and
//! `excluded_paths`.

/// Parse one value, failing on zero.
fn fallible(value: usize) -> Result<usize, ()> {
    if value == 0 {
        Err(())
    } else {
        Ok(value)
    }
}

/// Silenced at its own declaration.
#[allow(brain_type)]
pub struct Silenced {
    items: Vec<usize>,
}

impl Silenced {
    /// Walk the items with plenty of branching.
    pub fn run(&mut self) -> Result<usize, ()> {
        let mut total = 0;
        for item in &self.items {
            if *item > 0 {
                total += 1;
            }
            if *item > 1 {
                total += 1;
            }
            if *item > 2 {
                total += 1;
            }
        }
        total = fallible(total)?;
        if total > 10 {
            total += 1;
        }
        if total > 11 {
            total += 1;
        }
        if total > 12 {
            total += 1;
        }
        if total > 13 {
            total += 1;
        }
        if total > 14 {
            total += 1;
        }
        Ok(total)
    }
}

/// Reported at its own declaration.
pub struct Reported {
    items: Vec<usize>,
}

impl Reported {
    /// Walk the items with plenty of branching.
    pub fn run(&mut self) -> Result<usize, ()> {
        let mut total = 0;
        for item in &self.items {
            if *item > 0 {
                total += 1;
            }
            if *item > 1 {
                total += 1;
            }
            if *item > 2 {
                total += 1;
            }
        }
        total = fallible(total)?;
        if total > 10 {
            total += 1;
        }
        if total > 11 {
            total += 1;
        }
        if total > 12 {
            total += 1;
        }
        if total > 13 {
            total += 1;
        }
        if total > 14 {
            total += 1;
        }
        Ok(total)
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
