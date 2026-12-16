//! Connected boolean runs charge once per operator change (D-2).
//!
//! The first type pins a parenthesized run of like operators at one charge. The
//! second pins the three charges of `&&` / `||` / `&&` in operand order. The
//! third pins two separate runs across a call: `a && helper(b && c)` charges
//! once for the outer operator plus once for the run inside the call. The
//! fourth pins an authored operator inside a macro-generated expression: only
//! the authored `&&` charges, so the method costs one.

/// A same-operator run with a parenthesized right operand.
pub struct AndNested {
    left: bool,
    middle: bool,
    right: bool,
}

impl AndNested {
    /// Charge once although the run has two operator nodes.
    pub fn check(&self) -> bool {
        self.left && (self.middle && self.right)
    }
}

/// A mixed-operator run whose sequence changes twice.
pub struct MixedRun {
    first: bool,
    second: bool,
    third: bool,
    fourth: bool,
}

impl MixedRun {
    /// Charge three times: `&&`, `||`, `&&`.
    pub fn check(&self) -> bool {
        self.first && (self.second || self.third) && self.fourth
    }
}

/// Two separate runs separated by a call.
pub struct AcrossCall {
    first: bool,
    second: bool,
    third: bool,
}

impl AcrossCall {
    /// Charge once for each run.
    pub fn check(&self) -> bool {
        self.first && self.combine(self.second && self.third)
    }

    /// Combine two flags without branching.
    fn combine(&self, value: bool) -> bool { value }
}

/// An authored operator inside a macro-generated expression.
pub struct InMacro {
    first: bool,
    second: bool,
}

macro_rules! both {
    ($left:expr, $right:expr) => {
        $left && $right
    };
}

impl InMacro {
    /// Charge once: the macro's own operator is generated.
    pub fn check(&self) -> bool {
        both!(self.first, self.second)
    }
}

/// A generated root that captures an authored operator.
pub struct MixedOrigin {
    first: bool,
    second: bool,
    third: bool,
}

macro_rules! combine {
    ($left:expr, $right:expr) => {
        $left && $right
    };
}

impl MixedOrigin {
    /// Charge once: the authored `&&` inside the macro's operands survives a
    /// generated root.
    pub fn check(&self) -> bool {
        combine!(self.first && self.second, self.third)
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
