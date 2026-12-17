//! Behavioural tests for the arena/handle data model.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! ADR 0001, decision 4: map objects live in typed arenas; references are
//! index-plus-generation handles; removal invalidates old handles.

use doom_core::arena::{Arena, Handle};

#[test]
fn insert_then_get_returns_the_value() {
    let mut arena: Arena<&str> = Arena::new();
    let handle = arena.insert("imp");
    assert_eq!(arena.get(handle), Some(&"imp"));
    assert_eq!(arena.len(), 1);
}

#[test]
fn get_mut_mutates_in_place() {
    let mut arena: Arena<i32> = Arena::new();
    let handle = arena.insert(10);
    *arena.get_mut(handle).expect("live handle") += 5;
    assert_eq!(arena.get(handle), Some(&15));
}

#[test]
fn removed_handles_go_stale() {
    let mut arena: Arena<&str> = Arena::new();
    let first = arena.insert("a");
    assert_eq!(arena.remove(first), Some("a"));
    assert_eq!(arena.get(first), None);
    assert_eq!(arena.remove(first), None); // double removal is safe
    assert_eq!(arena.len(), 0);
}

#[test]
fn removed_slots_are_reused_with_a_new_generation() {
    let mut arena: Arena<u32> = Arena::new();
    let first = arena.insert(1);
    let _second = arena.insert(2);
    arena.remove(first);

    let reused = arena.insert(3);
    assert_eq!(reused.index(), first.index(), "slot is reused");
    assert_ne!(reused, first, "generation differs");
    assert_eq!(arena.get(reused), Some(&3));
    assert_eq!(arena.get(first), None, "stale handle must not resolve");
}

#[test]
fn stale_handle_does_not_leak_into_a_reused_slot() {
    let mut arena: Arena<&'static str> = Arena::new();
    let stale = arena.insert("old");
    arena.remove(stale);
    let fresh = arena.insert("new");
    // Both point at the same slot; only the fresh generation resolves.
    assert_eq!(stale.index(), fresh.index());
    assert_eq!(arena.get(stale), None);
    assert_eq!(arena.get(fresh), Some(&"new"));
    assert_eq!(arena.get_mut(stale), None);
}

#[test]
fn iteration_yields_live_items_in_index_order() {
    let mut arena: Arena<u32> = Arena::new();
    let a = arena.insert(10);
    let b = arena.insert(20);
    let c = arena.insert(30);
    arena.remove(b);
    let items: Vec<(Handle<u32>, &u32)> = arena.iter().collect();
    assert_eq!(items, vec![(a, &10), (c, &30)]);
}

#[test]
fn handles_are_plain_copyable_data() {
    // Handles must be cheap, serialisable references (ADR decision 4).
    let mut arena: Arena<u8> = Arena::new();
    let handle = arena.insert(1);
    let copy = handle;
    assert_eq!(copy, handle);
    assert_eq!(copy.index(), handle.index());
    assert_eq!(copy.generation(), handle.generation());
}

#[test]
fn many_slots_keep_working() {
    let mut arena: Arena<usize> = Arena::new();
    let handles: Vec<_> = (0..10_000).map(|i| arena.insert(i)).collect();
    for (i, handle) in handles.iter().enumerate() {
        assert_eq!(arena.get(*handle), Some(&i));
    }
    assert_eq!(arena.len(), 10_000);
}

#[test]
fn iteration_order_is_deterministic_across_identical_sequences() {
    // Contract (design doc M2, room4doom finding): tick iteration is stable
    // index order, and two arenas built from the identical insert/remove
    // sequence must yield identical visit orders — otherwise replay
    // determinism breaks.
    fn run_sequence() -> Vec<(usize, u32)> {
        let mut arena: Arena<u32> = Arena::new();
        let a = arena.insert(1);
        let b = arena.insert(2);
        let c = arena.insert(3);
        arena.remove(b);
        let d = arena.insert(4);
        arena.remove(a);
        let e = arena.insert(5);
        arena.remove(c);
        let _ = d;
        let _ = e;
        arena
            .iter()
            .map(|(handle, value)| (handle.index() as usize, *value))
            .collect()
    }
    let first = run_sequence();
    let second = run_sequence();
    assert_eq!(first, second);
    // Stable index order: slot 0 was freed and reused by 5, slot 1 by 4.
    assert_eq!(first, vec![(0, 5), (1, 4)]);
}
