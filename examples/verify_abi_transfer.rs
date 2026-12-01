//! Execute the real Rust codec and ledger on bytes emitted by reference Wasm.
use atto_profiler::{abi::{Kind, Record, Error, SIZE}, lifecycle::Ledger};
use std::io::Read;

fn replace_word(bytes: &[u8], offset: usize, value: u64) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    copy[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    copy
}

fn main() {
    let path = std::env::args_os().nth(1).expect("binary fixture path");
    let mut data = Vec::new();
    std::fs::File::open(path).expect("fixture")
        .take((4 * SIZE + 1) as u64).read_to_end(&mut data).expect("read fixture");
    assert_eq!(data.len(), 4 * SIZE);
    let mut ledger = Ledger::new(1, 1).unwrap();
    let mut rejected = 0;
    for (i, row) in data.chunks_exact(SIZE).enumerate() {
        let kind = [Kind::Allocation, Kind::Free, Kind::CpuSample, Kind::SpanDuration][i];
        let expected = Record {
            kind, stream: 1, sequence: i as u64, timestamp: 0x0102030405060708,
            site: 2, identity: if i < 2 { 3 } else { 0 },
            generation: if i < 2 { 1 } else { 0 }, value: [8, 0, u64::MAX, 17][i],
        };
        let record = Record::decode(row).expect("valid external record");
        assert_eq!(record, expected);
        assert_eq!(&record.encode().unwrap()[..], row);
        ledger.apply(record).expect("ordered stream");
        for offset in 2..8 {
            let mut bad = row.to_vec();
            bad[offset] = 1;
            assert_eq!(Record::decode(&bad), Err(Error::Reserved));
            rejected += 1;
        }
        let mut bad = row.to_vec();
        bad[0] = 2;
        assert_eq!(Record::decode(&bad), Err(Error::Version));
        bad[0] = 1; bad[1] = 5;
        assert_eq!(Record::decode(&bad), Err(Error::Kind));
        assert_eq!(Record::decode(&row[..63]), Err(Error::Length));
        let mut long = row.to_vec(); long.push(0);
        assert_eq!(Record::decode(&long), Err(Error::Length));
        for offset in [8, 32] {
            assert_eq!(Record::decode(&replace_word(row, offset, 0)), Err(Error::InvalidIdentity));
        }
        for offset in [40, 48] {
            let (value, error) = if i < 2 { (0, Error::InvalidIdentity) } else { (1, Error::Reserved) };
            assert_eq!(Record::decode(&replace_word(row, offset, value)), Err(error));
        }
        rejected += 8;
        if i == 1 || i == 2 {
            assert_eq!(Record::decode(&replace_word(row, 56, if i == 1 { 1 } else { 0 })), Err(Error::InvalidValue));
            rejected += 1;
        }
    }
    assert_eq!(rejected, 58);
    assert_eq!(ledger.finish(4, 0), Ok((0, 8)));
    assert!(ledger.finish(4, 1).is_err());
    assert!(ledger.finish(5, 0).is_err());
    println!("4 external records, 58 malformed variants, allocation ledger and terminal loss checks passed");
}
