use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ObservationCounts {
    pub matches: u64,
    pub wins: u64,
    pub losses: u64,
}

impl ObservationCounts {
    /// # Errors
    /// Returns an error when wins and losses do not equal the match count.
    pub fn validate(self) -> Result<Self> {
        if self.wins.checked_add(self.losses) != Some(self.matches) {
            return Err(Error::new(
                "Observation wins and losses must equal the match count",
            ));
        }
        Ok(self)
    }

    /// # Errors
    /// Returns an error when an observation count exceeds 64 bits.
    pub fn checked_add(self, other: Self) -> Result<Self> {
        let add = |first: u64, second: u64| {
            first
                .checked_add(second)
                .ok_or_else(|| Error::new("Combined observation count exceeds 64 bits"))
        };
        Ok(Self {
            matches: add(self.matches, other.matches)?,
            wins: add(self.wins, other.wins)?,
            losses: add(self.losses, other.losses)?,
        })
    }
}

/// # Errors
/// Returns an error when the count exceeds the exact integer range of an f64.
pub fn count_as_f64(count: u64) -> Result<f64> {
    if count > 1 << 53 {
        return Err(Error::new(
            "Observation count exceeds the exact integer range",
        ));
    }
    let high = u32::try_from(count >> 32)?;
    let low = u32::try_from(count & u64::from(u32::MAX))?;
    Ok(f64::from(high).mul_add(4_294_967_296.0, f64::from(low)))
}
