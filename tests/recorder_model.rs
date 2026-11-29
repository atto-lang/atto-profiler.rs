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

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct ThreeState {
    next: usize,
    loss: bool,
    pc: [u8; 3],
    seen: [Option<usize>; 3],
    assigned: [Option<usize>; 3],
    data: [Option<usize>; 3],
    published: [bool; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mutation {
    None,
    NoCas,
    NoLoss,
    EarlyPublish,
}

fn explore_three(cap: usize, mutation: Mutation) -> Result<(usize, usize, usize), &'static str> {
    let initial = ThreeState {
        next: 0, loss: false, pc: [0; 3], seen: [None; 3],
        assigned: [None; 3], data: [None; 3], published: [false; 3],
    };
    let mut stack = vec![initial];
    let mut visited = HashSet::new();
    let (mut edges, mut leaves) = (0, 0);
    while let Some(s) = stack.pop() {
        if !visited.insert(s) { continue; }
        if s.next > cap { return Err("capacity"); }
        let assigned: Vec<_> = s.assigned.iter().flatten().copied().collect();
        if assigned.iter().copied().collect::<HashSet<_>>().len() != assigned.len() {
            return Err("duplicate reservation");
        }
        for i in 0..cap {
            if s.published[i] && !s.data[i].is_some_and(|p| s.assigned[p] == Some(i)) {
                return Err("publication without matching data");
            }
        }
        if s.pc == [4; 3] {
            leaves += 1;
            if s.published[..s.next].iter().any(|x| !x) {
                return Err("unpublished terminal slot");
            }
            if s.loss != (s.next < 3) { return Err("loss mismatch"); }
            if s.data[..s.next].iter().enumerate().any(|(i, x)| {
                !x.is_some_and(|p| s.assigned[p] == Some(i))
            }) { return Err("data attribution"); }
            continue;
        }
        for p in 0..3 {
            let mut t = s;
            match s.pc[p] {
                0 => { t.seen[p] = Some(s.next); t.pc[p] = 1; }
                1 => {
                    let n = s.seen[p].unwrap();
                    if n >= cap || (n != s.next && mutation != Mutation::NoCas) {
                        if mutation != Mutation::NoLoss { t.loss = true; }
                        t.pc[p] = 4;
                    } else {
                        t.assigned[p] = Some(n); t.next = n + 1; t.pc[p] = 2;
                    }
                }
                2 => {
                    let n = s.assigned[p].unwrap();
                    if mutation == Mutation::EarlyPublish { t.published[n] = true; }
                    else { t.data[n] = Some(p); }
                    t.pc[p] = 3;
                }
                3 => {
                    let n = s.assigned[p].unwrap();
                    if mutation == Mutation::EarlyPublish { t.data[n] = Some(p); }
                    else { t.published[n] = true; }
                    t.pc[p] = 4;
                }
                4 => continue,
                _ => unreachable!(),
            }
            edges += 1;
            stack.push(t);
        }
    }
    Ok((visited.len(), edges, leaves))
}

#[test]
fn three_producer_interleavings_and_negative_controls() {
    // An abstract sequentially consistent model: one data-write action per
    // producer, no slot reuse, valid input, one attempt per producer.
    // Not a proof of Rust's weak-memory semantics or wait-free execution.
    for (cap, expected) in [(0, (27, 54, 1)), (1, (233, 444, 12)),
        (2, (530, 1056, 21)), (3, (638, 1308, 21))] {
        assert_eq!(explore_three(cap, Mutation::None), Ok(expected));
    }
    assert_eq!(explore_three(2, Mutation::NoCas), Err("duplicate reservation"));
    assert_eq!(explore_three(2, Mutation::NoLoss), Err("loss mismatch"));
    assert_eq!(explore_three(2, Mutation::EarlyPublish), Err("publication without matching data"));
}
