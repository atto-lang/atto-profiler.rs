//! Exhaustive abstract interleavings. No Rust atomic refinement claim.
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct State {
    next: usize,
    loss: bool,
    slots: [Option<usize>; 2],
    pc: [u8; 2],
    seen: [Option<usize>; 2],
    assigned: [Option<usize>; 2],
}

fn explore(cap: usize, s: State, visited: &mut HashSet<State>, edges: &mut usize, leaves: &mut usize) {
    if !visited.insert(s) { return; }
    assert!(s.next <= cap);
    if let (Some(a), Some(b)) = (s.assigned[0], s.assigned[1]) { assert_ne!(a,b); }
    assert!(s.assigned.iter().flatten().all(|&n| n < s.next));
    if s.pc == [4,4] {
        assert!(s.slots[..s.next].iter().all(Option::is_some));
        let owners: HashSet<_> = s.slots[..s.next].iter().flatten().copied().collect();
        assert_eq!(owners.len(), s.next);
        assert_eq!(s.loss, s.next < 2);
        *leaves += 1;
        return;
    }
    for i in 0..2 {
        let mut t = s;
        match s.pc[i] {
            0 => { t.seen[i] = Some(s.next); t.pc[i] = 1; }
            1 => {
                let n = s.seen[i].unwrap();
                if n >= cap || n != s.next { t.loss = true; t.pc[i] = 4; }
                else { t.assigned[i] = Some(n); t.next += 1; t.pc[i] = 2; }
            }
            2 => t.pc[i] = 3,
            3 => { t.slots[s.assigned[i].unwrap()] = Some(i); t.pc[i] = 4; }
            4 => continue,
            _ => unreachable!(),
        }
        *edges += 1;
        explore(cap,t,visited,edges,leaves);
    }
}

#[test]
fn bounded_two_producer_interleavings() {
    for (cap, expected) in [(0,(9,12,1)),(1,(34,46,4)),(2,(46,66,4))] {
        let initial = State { next: 0, loss: false, slots: [None;2], pc: [0;2],
            seen: [None;2], assigned: [None;2] };
        let mut visited = HashSet::new();
        let (mut edges, mut leaves) = (0,0);
        explore(cap,initial,&mut visited,&mut edges,&mut leaves);
        assert_eq!((visited.len(),edges,leaves),expected);
    }
}
