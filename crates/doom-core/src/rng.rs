//! The original DOOM random-number generation, ported from Chocolate DOOM
//! `m_random.c` (GPL-2.0-or-later). Two indices share the 256-byte
//! table: `p_random` drives gameplay (part of serialised game state so
//! that replays are reproducible), `random` drives cosmetic effects
//! (ADR 0001, decisions 3 and 5).

/// The vanilla random table.
pub static RNDTABLE: [u8; 256] = [
    0, 8, 109, 220, 222, 241, 149, 107, 75, 248, 254, 140, 16, 66, 74, 21, 211, 47, 80, 242, 154,
    27, 205, 128, 161, 89, 77, 36, 95, 110, 85, 48, 212, 140, 211, 249, 22, 79, 200, 50, 28, 188,
    52, 140, 202, 120, 68, 145, 62, 70, 184, 190, 91, 197, 152, 224, 149, 104, 25, 178, 252, 182,
    202, 182, 141, 197, 4, 81, 181, 242, 145, 42, 39, 227, 156, 198, 225, 193, 219, 93, 122, 175,
    249, 0, 175, 143, 70, 239, 46, 246, 163, 53, 163, 109, 168, 135, 2, 235, 25, 92, 20, 145, 138,
    77, 69, 166, 78, 176, 173, 212, 166, 113, 94, 161, 41, 50, 239, 49, 111, 164, 70, 60, 2, 37,
    171, 75, 136, 156, 11, 56, 42, 146, 138, 229, 73, 146, 77, 61, 98, 196, 135, 106, 63, 197, 195,
    86, 96, 203, 113, 101, 170, 247, 181, 113, 80, 250, 108, 7, 255, 237, 129, 226, 79, 107, 112,
    166, 103, 241, 24, 223, 239, 120, 198, 58, 60, 82, 128, 3, 184, 66, 143, 224, 145, 224, 81,
    206, 163, 45, 63, 90, 168, 114, 59, 33, 159, 95, 28, 139, 123, 98, 125, 196, 15, 70, 194, 253,
    54, 14, 109, 226, 71, 17, 161, 93, 186, 87, 244, 138, 20, 52, 123, 251, 26, 36, 17, 46, 52,
    231, 232, 76, 31, 221, 84, 37, 216, 165, 212, 106, 197, 242, 98, 43, 39, 175, 254, 145, 190,
    84, 118, 222, 187, 136, 120, 163, 236, 249,
];

/// RNG state: both indices, plain data so it serialises with the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rng {
    prnd_index: u8,
    rnd_index: u8,
}

impl Rng {
    /// The state after M_ClearRandom: both indices zero.
    pub fn new() -> Rng {
        Rng::default()
    }

    /// Port of P_Random: advance first, then index. On u8, adding one
    /// wraps at 256, which is exactly the original's `& 0xff`.
    pub fn p_random(&mut self) -> u8 {
        self.prnd_index = self.prnd_index.wrapping_add(1);
        RNDTABLE[self.prnd_index as usize]
    }

    /// Port of P_Random (the rndindex variant).
    pub fn random(&mut self) -> u8 {
        self.rnd_index = self.rnd_index.wrapping_add(1);
        RNDTABLE[self.rnd_index as usize]
    }

    /// Port of P_Random() - P_Random() as an i32.
    pub fn p_random_difference(&mut self) -> i32 {
        self.p_random() as i32 - self.p_random() as i32
    }

    /// Port of M_ClearRandom.
    pub fn clear(&mut self) {
        self.prnd_index = 0;
        self.rnd_index = 0;
    }

    /// The raw state as plain bytes, for serialised game state.
    pub fn state_bytes(&self) -> (u8, u8) {
        (self.prnd_index, self.rnd_index)
    }

    /// Rebuilds a state from serialised bytes.
    pub fn from_byte_state(prnd_index: u8, rnd_index: u8) -> Rng {
        Rng {
            prnd_index,
            rnd_index,
        }
    }
}
