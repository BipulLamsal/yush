//! Seeded randomness and noise, bit-for-bit with the prototype's JavaScript
//! (`rng`, `hash`, `vnoise`), so geometry matches it exactly.

/// mulberry32, as in the prototype's `rng(seed)`.
pub struct Rng(i32);

impl Rng {
    pub fn new(seed: i32) -> Self {
        Rng(seed)
    }

    /// Next value in [0, 1).
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let s = self.0;
        let mut t = (s ^ ((s as u32) >> 15) as i32).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ ((t as u32) >> 7) as i32).wrapping_mul(61 | t)) ^ t;
        ((t ^ ((t as u32) >> 14) as i32) as u32) as f64 / 4_294_967_296.0
    }
}

/// Integer hash to [0, 1), the prototype's `hash(i, s)`.
pub fn hash(i: i64, s: i64) -> f64 {
    let (i, s) = (i as i32, s as i32);
    let mut h = i
        .wrapping_mul(374_761_393)
        .wrapping_add(s.wrapping_mul(668_265_263));
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    ((h ^ ((h as u32) >> 16) as i32) as u32) as f64 / 4_294_967_296.0
}

/// Smooth value noise in [-1, 1], the prototype's `vnoise(x, s)`.
pub fn vnoise(x: f64, s: i64) -> f64 {
    let i = x.floor();
    let f = x - i;
    let u = f * f * (3.0 - 2.0 * f);
    let (a, b) = (hash(i as i64, s), hash(i as i64 + 1, s));
    (a + (b - a) * u) * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference values computed with the prototype's JavaScript in Chromium.
    #[test]
    fn matches_javascript() {
        let mut r = Rng::new(7);
        let got: Vec<f64> = (0..3).map(|_| r.next()).collect();
        assert_eq!(got, JS_RNG7);
        assert_eq!(hash(3, 11), JS_HASH_3_11);
        assert_eq!(hash(-4, 23), JS_HASH_M4_23);
        assert_eq!(vnoise(12.37, 5), JS_VNOISE);
    }

    include!("rng_reference.rs");
}
