//! Many `From` impls do not make a type a brain type.
//!
//! Each conversion touches no field and is a single statement, so WMC stays
//! small and no method is a brain method.

/// A wrapper with many conversions.
pub struct Wrapper {
    value: usize,
}

impl From<u8> for Wrapper {
    /// Provide `from` for the fixture.
    fn from(value: u8) -> Self { Self { value: usize::from(value) } }
}

impl From<u16> for Wrapper {
    /// Provide `from` for the fixture.
    fn from(value: u16) -> Self { Self { value: usize::from(value) } }
}

impl From<u32> for Wrapper {
    /// Provide `from` for the fixture.
    fn from(value: u32) -> Self { Self { value: value as usize } }
}

impl From<usize> for Wrapper {
    /// Provide `from` for the fixture.
    fn from(value: usize) -> Self { Self { value } }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
