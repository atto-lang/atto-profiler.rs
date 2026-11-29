//! Reference wire codec: fixed-width, endian-defined, allocation-free.
pub const SIZE: usize = 64;
pub const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Kind {
    Allocation = 1,
    Free = 2,
    CpuSample = 3,
    SpanDuration = 4,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Record {
    pub kind: Kind,
    pub stream: u64,
    pub sequence: u64,
    pub timestamp: u64,
    pub site: u64,
    pub identity: u64,
    pub generation: u64,
    pub value: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Version,
    Kind,
    Reserved,
    InvalidIdentity,
    InvalidValue,
    Length,
}

impl Record {
    pub fn validate(&self) -> Result<(), Error> {
        if self.stream == 0 || self.site == 0 {
            return Err(Error::InvalidIdentity);
        }
        match self.kind {
            Kind::Allocation | Kind::Free => {
                if self.identity == 0 || self.generation == 0 {
                    return Err(Error::InvalidIdentity);
                }
                if self.kind == Kind::Free && self.value != 0 {
                    return Err(Error::InvalidValue);
                }
            }
            Kind::CpuSample | Kind::SpanDuration => {
                if self.identity != 0 || self.generation != 0 {
                    return Err(Error::Reserved);
                }
                if self.kind == Kind::CpuSample && self.value == 0 {
                    return Err(Error::InvalidValue);
                }
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<[u8; SIZE], Error> {
        self.validate()?;
        let mut bytes = [0; SIZE];
        bytes[0] = VERSION;
        bytes[1] = self.kind as u8;
        for (i, v) in [self.stream, self.sequence, self.timestamp, self.site,
            self.identity, self.generation, self.value].iter().enumerate() {
            bytes[8+i*8..16+i*8].copy_from_slice(&v.to_le_bytes());
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != SIZE {
            return Err(Error::Length);
        }
        if bytes[0] != VERSION {
            return Err(Error::Version);
        }
        if bytes[2..8].iter().any(|&b| b != 0) {
            return Err(Error::Reserved);
        }
        let kind = match bytes[1] {
            1 => Kind::Allocation,
            2 => Kind::Free,
            3 => Kind::CpuSample,
            4 => Kind::SpanDuration,
            _ => return Err(Error::Kind),
        };
        let mut fields = [0u64; 7];
        for (i, field) in fields.iter_mut().enumerate() {
            let mut v = [0; 8];
            v.copy_from_slice(&bytes[8+i*8..16+i*8]);
            *field = u64::from_le_bytes(v);
        }
        let r = Self {
            kind, stream: fields[0], sequence: fields[1], timestamp: fields[2],
            site: fields[3], identity: fields[4], generation: fields[5], value: fields[6],
        };
        r.validate()?;
        Ok(r)
    }
}
