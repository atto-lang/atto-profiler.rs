//! Single-stream, bounded lifetime ledger. Not a global allocator hook.
use crate::abi::{Kind, Record};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Sequence,
    Stream,
    Clock,
    Capacity,
    Stale,
    Live,
    Unknown,
    Overflow,
    Incomplete,
}

#[derive(Clone, Copy)]
struct Slot {
    generation: u64,
    live: Option<u64>,
    site: u64,
    allocated_at: u64,
}

/// Oldest observed live allocation, not a diagnosis of why it remains live.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Retention {
    pub identity: u64,
    pub generation: u64,
    pub site: u64,
    pub bytes: u64,
    pub age_ticks: u64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RetentionSnapshot {
    pub live_bytes: u64,
    pub peak_bytes: u64,
    pub live_allocations: usize,
    pub oldest: Option<Retention>,
}

pub struct Ledger {
    stream: u64,
    next: u64,
    time: u64,
    capacity: usize,
    slots: BTreeMap<u64, Slot>,
    live: u64,
    peak: u64,
    valid: bool,
}

impl Ledger {
    pub fn new(stream: u64, capacity: usize) -> Result<Self, Error> {
        if stream == 0 || capacity > 1_000_000 {
            return Err(Error::Invalid);
        }
        Ok(Self { stream, next: 0, time: 0, capacity, slots: BTreeMap::new(),
            live: 0, peak: 0, valid: true })
    }

    pub fn apply(&mut self, r: Record) -> Result<(), Error> {
        if !self.valid {
            return Err(Error::Incomplete);
        }
        let result = self.apply_inner(r);
        if result.is_err() {
            self.valid = false;
        }
        result
    }

    fn apply_inner(&mut self, r: Record) -> Result<(), Error> {
        r.validate().map_err(|_| Error::Invalid)?;
        if r.stream != self.stream { return Err(Error::Stream); }
        if r.sequence != self.next { return Err(Error::Sequence); }
        if r.timestamp < self.time { return Err(Error::Clock); }
        let next = self.next.checked_add(1).ok_or(Error::Overflow)?;
        match r.kind {
            Kind::Allocation => {
                if let Some(old) = self.slots.get(&r.identity) {
                    if old.live.is_some() { return Err(Error::Live); }
                    if r.generation <= old.generation { return Err(Error::Stale); }
                } else if self.slots.len() == self.capacity {
                    return Err(Error::Capacity);
                }
                let live = self.live.checked_add(r.value).ok_or(Error::Overflow)?;
                self.slots.insert(r.identity, Slot { generation: r.generation, live: Some(r.value), site: r.site, allocated_at: r.timestamp });
                self.live = live;
                self.peak = self.peak.max(live);
            }
            Kind::Free => {
                let old = self.slots.get_mut(&r.identity).ok_or(Error::Unknown)?;
                if old.generation != r.generation { return Err(Error::Stale); }
                let bytes = old.live.ok_or(Error::Unknown)?;
                let live = self.live.checked_sub(bytes).ok_or(Error::Overflow)?;
                old.live = None;
                self.live = live;
            }
            _ => {}
        }
        self.next = next;
        self.time = r.timestamp;
        Ok(())
    }

    /// Allocation-free snapshot over the bounded existing identity inventory.
    /// Requires an independently observed sequence, loss count and same-clock
    /// observation time. Does not infer owner, escrow, pin or leak cause.
    /// Ties choose the smallest identity, independent of insertion order.
    pub fn retention_snapshot(&self, terminal_next:u64, dropped:u64, now:u64) -> Result<RetentionSnapshot,Error> {
        let (live_bytes,peak_bytes)=self.finish(terminal_next,dropped)?;
        if now<self.time{return Err(Error::Clock)}
        let mut oldest:Option<Retention>=None;
        let mut live_allocations=0usize;
        let mut sum=0u64;
        for (&identity,s) in &self.slots{
            if let Some(bytes)=s.live{
                live_allocations+=1;
                sum=sum.checked_add(bytes).ok_or(Error::Overflow)?;
                let r=Retention{identity,generation:s.generation,site:s.site,bytes,age_ticks:now.checked_sub(s.allocated_at).ok_or(Error::Clock)?};
                if oldest.as_ref().is_none_or(|o|r.age_ticks>o.age_ticks){oldest=Some(r);}
            }
        }
        if sum!=live_bytes{return Err(Error::Incomplete)}
        Ok(RetentionSnapshot{live_bytes,peak_bytes,live_allocations,oldest})
    }

    /// Caller must provide the independently observed terminal sequence and loss.
    /// Exact only for a stream starting with an empty allocation inventory.
    pub fn finish(&self, terminal_next: u64, dropped: u64) -> Result<(u64,u64), Error> {
        if !self.valid || dropped != 0 || terminal_next != self.next {
            return Err(Error::Incomplete);
        }
        Ok((self.live,self.peak))
    }
}

#[cfg(test)]
mod retention_tests {
    use super::*;
    fn record(kind:Kind,sequence:u64,timestamp:u64,identity:u64,generation:u64,value:u64,site:u64)->Record {
        Record{kind,stream:1,sequence,timestamp,identity,generation,value,site}
    }
    #[test]
    fn retention_snapshot_generation_and_loss(){
        for size in 1..=64u64{
            let mut l=Ledger::new(1,2).unwrap();
            l.apply(record(Kind::Allocation,0,10,2,1,size,20)).unwrap();
            l.apply(record(Kind::Allocation,1,10,1,1,2*size,10)).unwrap();
            let s=l.retention_snapshot(2,0,30).unwrap();
            assert_eq!((s.live_bytes,s.peak_bytes,s.live_allocations),(3*size,3*size,2));
            assert_eq!(s.oldest,Some(Retention{identity:1,generation:1,site:10,bytes:2*size,age_ticks:20}));
            assert_eq!(l.retention_snapshot(1,0,30),Err(Error::Incomplete));
            assert_eq!(l.retention_snapshot(2,1,30),Err(Error::Incomplete));
            assert_eq!(l.retention_snapshot(2,0,9),Err(Error::Clock));
            l.apply(record(Kind::Free,2,11,1,1,0,99)).unwrap();
            l.apply(record(Kind::Allocation,3,12,1,2,size,11)).unwrap();
            assert_eq!(l.retention_snapshot(4,0,30).unwrap().oldest.unwrap().identity,2);
            l.apply(record(Kind::Free,4,13,2,1,0,99)).unwrap();
            assert_eq!(l.retention_snapshot(5,0,30).unwrap().oldest,Some(Retention{identity:1,generation:2,site:11,bytes:size,age_ticks:18}));
            l.apply(record(Kind::Free,5,14,1,2,0,99)).unwrap();
            let end=l.retention_snapshot(6,0,30).unwrap();
            assert_eq!((end.live_bytes,end.live_allocations,end.oldest),(0,0,None));
            assert_eq!(l.apply(record(Kind::Free,6,15,1,2,0,99)),Err(Error::Unknown));
            assert_eq!(l.retention_snapshot(6,0,30),Err(Error::Incomplete));
        }
    }
}
