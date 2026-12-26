//! Numbers that look random and are the same on every run.

/// Marsaglia's xorshift.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u64::try_from(sides).map_or(0, |sides| usize::try_from(self.0 % sides).unwrap_or(0))
    }

    /// One of `all`, or `other` when there is none.
    pub(crate) fn pick<T: Copy>(&mut self, all: &[T], other: T) -> T {
        all.get(self.roll(all.len().max(1)))
            .copied()
            .unwrap_or(other)
    }
}
