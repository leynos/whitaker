//! Enum methods that `match self` cohere through the synthetic `self` field.
//!
//! Each method inspects the whole value, so D-11 records one shared access and
//! LCOM4 stays at one however many methods the enum has.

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
    /// Reports whether the machine has work left.
    pub fn is_active(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Running(_) => true,
            Self::Done => false,
        }
    }

    /// Reports whether the machine has finished.
    pub fn is_done(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Running(_) => false,
            Self::Done => true,
        }
    }

    /// Reports the current step.
    pub fn step(&self) -> usize {
        match self {
            Self::Idle => 0,
            Self::Running(step) => *step,
            Self::Done => usize::MAX,
        }
    }
}

fn main() {}
