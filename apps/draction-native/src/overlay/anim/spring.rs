//! The damped-spring channel and the tiny seeded RNG the engine uses.
//!
//! Both are pure: no iced types, no allocation, no clock. The spring is
//! integrated with a fixed substep by the [`Animator`](super::Animator); the
//! RNG is a xorshift64 so the blink and idle-act schedules are reproducible
//! from a seed (the spec asks for a seeded RNG and no new crate).

/// Spring stiffness `k` (acceleration per unit displacement).
///
/// Chosen so the natural frequency (~2.2 Hz) is far above the idle breathing
/// rate (0.31 Hz) — the spring tracks the breathing sine almost exactly — while
/// still bouncing on state changes. Critical damping would be `2*sqrt(k)` ≈ 28;
/// [`DAMPING`] sits just below it for a little overshoot on hops.
pub const STIFFNESS: f32 = 200.0;
/// Spring damping `c` (velocity per unit velocity).
pub const DAMPING: f32 = 24.0;

/// One damped-spring channel, integrated with semi-implicit Euler.
///
/// A channel tracks [`target`](Self::target); [`step`](Self::step) advances it
/// by a fixed substep. Because velocity carries across steps, a state change
/// that moves the target never makes the pose jump.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    /// Current value.
    pub position: f32,
    /// Current rate of change.
    pub velocity: f32,
    /// Where the spring is pulling.
    pub target: f32,
}

impl Spring {
    /// A spring at rest at `position`, pulling toward it.
    pub fn new(position: f32) -> Self {
        Self {
            position,
            velocity: 0.0,
            target: position,
        }
    }

    /// Point the spring at a new target, keeping position and velocity.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Snap to `position` with no velocity (used when a preview resets).
    pub fn reset(&mut self, position: f32) {
        self.position = position;
        self.velocity = 0.0;
        self.target = position;
    }

    /// Advance one fixed substep of `h` seconds toward the target.
    pub fn step(&mut self, h: f32) {
        let acceleration = STIFFNESS * (self.target - self.position) - DAMPING * self.velocity;
        self.velocity += acceleration * h;
        self.position += self.velocity * h;
    }
}

/// A xorshift64 RNG. Seeded, so blink and idle-act timing is reproducible.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// A generator seeded with `seed`. A zero seed is nudged off zero, because
    /// xorshift64 is stuck at zero.
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    /// The next 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A uniform float in `[lo, hi)`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        // 53 random bits, the mantissa width of an f32, as a fraction of 1.
        let unit = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        lo + (hi - lo) * unit as f32
    }

    /// True with probability `p` (0..1).
    pub fn chance(&mut self, p: f32) -> bool {
        self.range(0.0, 1.0) < p
    }
}

#[cfg(test)]
mod tests {
    use super::{Rng, Spring};

    /// The same seed produces the same sequence, and different seeds diverge.
    #[test]
    fn rng_is_seeded_and_reproducible() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        let mut c = Rng::new(8);
        for _ in 0..16 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_ne!(a.next_u64(), c.next_u64());
    }

    /// A zero seed must not stick at zero.
    #[test]
    fn rng_zero_seed_still_moves() {
        let mut rng = Rng::new(0);
        assert_ne!(rng.next_u64(), 0);
    }

    /// `range` stays inside its bounds over many draws.
    #[test]
    fn rng_range_stays_in_bounds() {
        let mut rng = Rng::new(12345);
        for _ in 0..1000 {
            let value = rng.range(2.5, 6.0);
            assert!((2.5..6.0).contains(&value), "{value} outside [2.5, 6.0)");
        }
    }

    /// A spring at rest stays put; pulled toward a target it converges.
    #[test]
    fn spring_converges_to_target() {
        let mut spring = Spring::new(1.0);
        spring.set_target(2.0);
        for _ in 0..2000 {
            spring.step(1.0 / 120.0);
        }
        assert!((spring.position - 2.0).abs() < 1e-3);
        assert!(spring.velocity.abs() < 1e-3);
    }

    /// The spring is stable at the fixed substep (no blow-up from a large k).
    #[test]
    fn spring_is_stable_at_the_substep() {
        let mut spring = Spring::new(0.0);
        spring.set_target(1.0);
        for _ in 0..10_000 {
            spring.step(1.0 / 120.0);
            assert!(spring.position.abs() < 10.0, "spring blew up");
        }
    }
}
