//! Behavioural tests for the original DOOM random-number generation.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The sequence is the vanilla `rndtable` driven exactly like
//! `m_random.c`: increment the index first, then look up.

use doom_core::rng::Rng;

#[test]
fn p_random_follows_the_vanilla_sequence() {
    let mut rng = Rng::new();
    // First call increments to index 1: rndtable[1] == 8.
    assert_eq!(rng.p_random(), 8);
    assert_eq!(rng.p_random(), 109);
    assert_eq!(rng.p_random(), 220);
}

#[test]
fn p_random_wraps_at_256_entries() {
    let mut rng = Rng::new();
    for _ in 0..254 {
        rng.p_random();
    }
    // Call 255 increments to index 255: rndtable[255] == 249. The next
    // call wraps to index 0: rndtable[0] == 0.
    assert_eq!(rng.p_random(), 249);
    assert_eq!(rng.p_random(), 0);
    assert_eq!(rng.p_random(), 8);
}

#[test]
fn p_random_difference_spans_two_calls() {
    let mut rng = Rng::new();
    // P_Random() - P_Random() in the original: 8 - 109 = -101.
    assert_eq!(rng.p_random_difference(), -101);
}

#[test]
fn random_uses_its_own_index() {
    let mut rng = Rng::new();
    assert_eq!(rng.random(), 8); // rndindex path
    assert_eq!(rng.p_random(), 8); // prndindex path, unaffected
    assert_eq!(rng.random(), 109);
}

#[test]
fn clear_resets_both_indices_to_the_original_state() {
    let mut rng = Rng::new();
    rng.p_random();
    rng.random();
    rng.clear();
    assert_eq!(rng.p_random(), 8);
    assert_eq!(rng.random(), 8);
}

#[test]
fn rng_state_is_plain_copyable_data() {
    // The RNG state must be serialisable game state (ADR 0001, decision 3):
    // Copy, no interior mutability, no heap. A copied state replays the
    // same sequence as the original.
    let mut rng = Rng::new();
    rng.p_random();
    let mut snapshot = rng;
    rng.p_random();
    assert_eq!(snapshot.p_random(), 109);
    assert_eq!(rng.p_random(), 220);
}
