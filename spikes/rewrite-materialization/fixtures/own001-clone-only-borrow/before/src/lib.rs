//! A configuration summariser whose clone is only ever borrowed.

/// Configuration read by the summariser.
pub struct Config {
    /// The configuration's name.
    pub name: String,
}

/// Counts the characters in `text`.
fn measure(text: &str) -> usize {
    text.chars().count()
}

/// Counts the vowels in `text`.
fn count_vowels(text: &str) -> usize {
    text.chars()
        .filter(|character| "aeiou".contains(*character))
        .count()
}

/// Summarises `config` by measuring and counting its name.
pub fn summarise(config: &Config) -> usize {
    let mut total = 0;
    let label = config.name.clone();

    // Measure before counting so totals line up.
    total += measure(&label);
    total += count_vowels(&label);
    total
}
