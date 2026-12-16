//! A type whose weighted complexity alone reaches the deny threshold.
//!
//! Default thresholds: twelve methods of cognitive complexity nine give WMC
//! 108, so the deny rule fires on `WMC >= 100` even though the methods are
//! cohesive and none is a brain method.

/// Steps a pipeline through twelve stages.
pub struct Pipeline {
    stage: usize,
}

impl Pipeline {
    /// Advance one stage.
    pub fn step0(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step1(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step2(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step3(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step4(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step5(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step6(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step7(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step8(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step9(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step10(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }

    /// Advance one stage.
    pub fn step11(&mut self) -> usize {
        let mut stage = self.stage;
        if self.stage > 0 { self.stage += 1; }
        if self.stage > 1 { self.stage += 1; }
        if self.stage > 2 { self.stage += 1; }
        if self.stage > 3 { self.stage += 1; }
        if self.stage > 4 { self.stage += 1; }
        if self.stage > 5 { self.stage += 1; }
        if self.stage > 6 { self.stage += 1; }
        if self.stage > 7 { self.stage += 1; }
        if self.stage > 8 { self.stage += 1; }
        stage
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
