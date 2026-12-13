//! Reference accounting of supplied sample counters, not a sampling collector.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Counters {
    pub observed: u64,
    pub unattributed: u64,
    /// None means loss was not measured. Never substitute zero.
    pub dropped: Option<u64>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { InvalidCounters }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Coverage {
    pub attributed: u64,
    pub observed: u64,
    pub dropped: Option<u64>,
    pub accounted_total: Option<u128>,
}
impl Counters {
    pub fn coverage(self) -> Result<Coverage, Error> {
        let attributed = self.observed.checked_sub(self.unattributed).ok_or(Error::InvalidCounters)?;
        Ok(Coverage {
            attributed, observed:self.observed, dropped:self.dropped,
            accounted_total:self.dropped.map(|d|u128::from(self.observed)+u128::from(d)),
        })
    }
}
impl Coverage {
    /// Exact ratio of attributed to observed samples; not CPU utilization.
    pub fn attribution_ratio(self) -> Option<(u64,u64)> {
        (self.observed!=0).then_some((self.attributed,self.observed))
    }
    /// Ratio only over accounted observations and reported drops. Does not
    /// establish capture completeness or statistically representative sampling.
    pub fn capture_ratio(self) -> Option<(u128,u128)> {
        let total=self.accounted_total?;
        (total!=0).then_some((u128::from(self.observed),total))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_loss_and_empty_are_not_full_coverage() {
        let c=Counters{observed:0,unattributed:0,dropped:None}.coverage().unwrap();
        assert_eq!(c.capture_ratio(),None);
        assert_eq!(c.attribution_ratio(),None);
        let c=Counters{observed:5,unattributed:1,dropped:None}.coverage().unwrap();
        assert_eq!(c.attribution_ratio(),Some((4,5)));
        assert_eq!(c.capture_ratio(),None);
    }
    #[test]
    fn wide_denominator_and_invalid_counter() {
        let c=Counters{observed:u64::MAX,unattributed:0,dropped:Some(u64::MAX)}.coverage().unwrap();
        assert_eq!(c.capture_ratio(),Some((u128::from(u64::MAX),2*u128::from(u64::MAX))));
        assert_eq!(Counters{observed:1,unattributed:2,dropped:Some(0)}.coverage(),Err(Error::InvalidCounters));
    }
    #[test]
    fn exhaustive_small_counter_model() {
        for observed in 0..=8 {for unknown in 0..=8 {for dropped in 0..=8 {
            let result=Counters{observed,unattributed:unknown,dropped:Some(dropped)}.coverage();
            if unknown>observed {assert_eq!(result,Err(Error::InvalidCounters));continue;}
            let c=result.unwrap();
            assert_eq!(c.attributed+unknown,observed);
            assert_eq!(c.accounted_total,Some(u128::from(observed)+u128::from(dropped)));
            assert_eq!(c.capture_ratio().is_none(),observed+dropped==0);
        }}}
    }
}
