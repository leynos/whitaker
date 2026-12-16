//! Enum methods that `match self` cohere through the synthetic `self` field.
//!
//! Each method inspects the whole value, so D-11 records one shared access and
//! LCOM4 stays at one however many methods the enum has. The configured warn
//! threshold is reachable: both methods are brain methods, WMC is 14, and
//! without the shared `self` access the two field-free methods would form two
//! LCOM4 components and warn.

/// A small state machine.
pub enum State {
    /// Not started.
    Idle,
    /// Part-way through.
    Running(usize),
    /// Finished.
    Done,
}

impl State {
    /// Report whether the machine has work left.
    pub fn is_active(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Running(step) => {
                if *step == 0 {
                    return false;
                }
                if *step % 2 == 0 {
                    return true;
                }
                if *step > 3 {
                    return true;
                }
                false
            }
            Self::Done => false,
        }
    }

    /// Report whether the machine has finished.
    pub fn is_done(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Running(step) => {
                if *step == 0 {
                    return false;
                }
                if *step % 2 == 0 {
                    return false;
                }
                if *step > 3 {
                    return true;
                }
                false
            }
            Self::Done => true,
        }
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
