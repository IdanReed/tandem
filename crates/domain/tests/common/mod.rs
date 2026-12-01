//! Helpers shared by the ported upstream tests.
#![allow(dead_code)]

/// Upstream `assertCloseTo(expected, actual, epsilon)`.
#[track_caller]
pub fn assert_close_to(expected: f64, actual: f64, epsilon: f64) {
    let diff = (expected - actual).abs();
    assert!(
        diff <= epsilon,
        "Expected {expected} ± {epsilon}, but got {actual} (diff={diff})"
    );
}

/// `kotlin.random.Random(seed: Long)` (`XorWowRandom`), so tests that draw
/// random data see the same sequence as upstream.
pub struct KotlinRandom {
    x: i32,
    y: i32,
    z: i32,
    w: i32,
    v: i32,
    addend: i32,
}

impl KotlinRandom {
    pub fn new(seed: i64) -> Self {
        let seed1 = seed as i32;
        let seed2 = (seed >> 32) as i32;
        let mut r = KotlinRandom {
            x: seed1,
            y: seed2,
            z: 0,
            w: 0,
            v: !seed1,
            addend: (seed1 << 10) ^ ((seed2 as u32) >> 4) as i32,
        };
        for _ in 0..64 {
            r.next_int();
        }
        r
    }

    pub fn next_int(&mut self) -> i32 {
        let mut t = self.x;
        t ^= ((t as u32) >> 2) as i32;
        self.x = self.y;
        self.y = self.z;
        self.z = self.w;
        let v0 = self.v;
        self.w = v0;
        t = (t ^ (t << 1)) ^ v0 ^ (v0 << 4);
        self.v = t;
        self.addend = self.addend.wrapping_add(362_437);
        t.wrapping_add(self.addend)
    }

    pub fn next_bits(&mut self, bit_count: u32) -> i32 {
        let n = self.next_int();
        ((n as u32) >> (32 - bit_count)) as i32 & (-(bit_count as i32) >> 31)
    }

    pub fn next_boolean(&mut self) -> bool {
        self.next_bits(1) != 0
    }
}
