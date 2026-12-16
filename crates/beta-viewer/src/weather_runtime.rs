//! 20 Hz world clock and Overworld weather for the viewer.
//!
//! The weather model itself is the accepted native-verified
//! `beta_core::weather::WeatherState`; this module only wires persisted
//! `level.dat` fields and the world RNG into it and owns the viewer's world
//! clock. It is driven once per game tick by the same 50 ms controller loop
//! as the rest of the world, so no second accumulator can drift.
//!
//! Native `fd.r` is an unseeded `java.util.Random`; the viewer deliberately
//! pins it to the world seed so a replay is deterministic. Native `fd.l()`
//! ticks the weather before incrementing the level time, and the time is a
//! wrapping Java `long`.

use beta_core::{
    java_random::JavaRandom,
    light::{LightDimension, LightError, celestial_angle, sky_subtraction},
    weather::WeatherState,
};

/// One 20 Hz tick of world state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherTick {
    pub world_time: i64,
    pub weather: WeatherState,
}

/// Scalar sky sample derived from the accepted clear-weather light model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkySample {
    pub celestial_angle: f32,
    pub subtraction: u8,
    /// Normalized daylight: 1 at noon, 0 at full night.
    pub factor: f32,
}

/// Maps a sky subtraction (0..=11) to normalized daylight. Monotone
/// non-increasing; a viewer presentation helper, not a native formula.
#[must_use]
pub fn daylight_factor(subtraction: u8) -> f32 {
    let subtraction = f32::from(subtraction.min(11));
    1.0 - subtraction / 11.0
}

#[derive(Debug, Clone)]
pub struct WeatherRuntime {
    state: WeatherState,
    rng: JavaRandom,
    world_time: i64,
    dimension: i32,
}

impl WeatherRuntime {
    /// `world_time` is the saved level time; the four weather fields are the
    /// persisted level.dat booleans and timers.
    pub fn from_level_data(
        seed: i64,
        world_time: i64,
        rain_time: i32,
        raining: bool,
        thunder_time: i32,
        thundering: bool,
        dimension: i32,
    ) -> Self {
        Self {
            state: WeatherState::from_level_data(rain_time, raining, thunder_time, thundering),
            rng: JavaRandom::new(seed),
            world_time,
            dimension,
        }
    }

    #[must_use]
    pub const fn world_time(&self) -> i64 {
        self.world_time
    }

    /// Active dimension id (0 Overworld, -1 Nether).
    #[must_use]
    pub const fn dimension(&self) -> i32 {
        self.dimension
    }

    /// Switch the active dimension (DIMENSIONS-003-A02): weather ticks
    /// stop in the Nether and `sky()` reports the Nether subtraction
    /// (11). World time, weather state and the world RNG are untouched.
    pub fn set_dimension(&mut self, dimension: i32) {
        self.dimension = dimension;
    }

    #[must_use]
    pub const fn state(&self) -> &WeatherState {
        &self.state
    }

    /// Native weather is an Overworld provider feature; the Nether provider
    /// exits before touching timers, intensities or the world RNG.
    #[must_use]
    pub const fn weather_enabled(&self) -> bool {
        self.dimension == 0
    }

    /// One game tick: `fd.m()` weather update first, then `ei.f() + 1`.
    pub fn tick(&mut self) -> WeatherTick {
        self.state.tick(self.weather_enabled(), &mut self.rng);
        self.world_time = self.world_time.wrapping_add(1);
        WeatherTick {
            world_time: self.world_time,
            weather: self.state,
        }
    }

    /// Interpolated scalar sky sample for the current clock and dimension.
    pub fn sky(&self, partial_tick: f32) -> Result<SkySample, LightError> {
        let dimension = if self.dimension == 0 {
            LightDimension::Overworld
        } else {
            LightDimension::Nether
        };
        let angle = celestial_angle(self.world_time, partial_tick, dimension)?;
        let subtraction = sky_subtraction(self.world_time, partial_tick, dimension)?;
        Ok(SkySample {
            celestial_angle: angle,
            subtraction,
            factor: daylight_factor(subtraction),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: i64 = 42;
    const START_TIME: i64 = 6_000;
    const RAIN_TIME: i32 = 100;
    const THUNDER_TIME: i32 = 5_000;

    fn runtime() -> WeatherRuntime {
        WeatherRuntime::from_level_data(SEED, START_TIME, RAIN_TIME, false, THUNDER_TIME, false, 0)
    }

    #[test]
    fn runtime_replays_the_accepted_native_weather_model() {
        let mut runtime = runtime();
        let mut state = WeatherState::from_level_data(RAIN_TIME, false, THUNDER_TIME, false);
        let mut rng = JavaRandom::new(SEED);
        for tick in 0..2_000_i64 {
            runtime.tick();
            state.tick(true, &mut rng);
            assert_eq!(*runtime.state(), state, "tick {tick}");
            assert_eq!(runtime.world_time(), START_TIME + tick + 1);
        }
    }

    #[test]
    fn pinned_level_data_is_deterministic() {
        let mut first = runtime();
        let mut second = runtime();
        for _ in 0..24_000 {
            assert_eq!(first.tick(), second.tick());
        }
        let state = *first.state();
        // Literal regression pin of the sequence above.
        assert_eq!(first.world_time(), START_TIME + 24_000);
        assert_eq!(
            (
                state.raining,
                state.rain_time,
                state.thundering,
                state.thunder_time
            ),
            (false, 140_116, false, 72_613)
        );
        assert_eq!(state.rain.to_bits(), 0x0000_0000);
        assert_eq!(state.thunder.to_bits(), 0x0000_0000);
    }

    #[test]
    fn nether_does_not_advance_weather_or_consume_the_world_rng() {
        let mut nether = WeatherRuntime::from_level_data(
            SEED,
            START_TIME,
            RAIN_TIME,
            true,
            THUNDER_TIME,
            true,
            -1,
        );
        let before = *nether.state();
        for _ in 0..100 {
            nether.tick();
        }
        assert_eq!(*nether.state(), before);
        assert_eq!(nether.world_time(), START_TIME + 100);
        // The world RNG is untouched: the next draw equals a fresh sequence.
        let mut untouched = JavaRandom::new(SEED);
        assert_eq!(
            nether.rng.next_int_bound(10_000).unwrap(),
            untouched.next_int_bound(10_000).unwrap()
        );
    }

    #[test]
    fn world_time_wraps_like_a_java_long() {
        let mut runtime = WeatherRuntime::from_level_data(
            SEED,
            i64::MAX,
            RAIN_TIME,
            false,
            THUNDER_TIME,
            false,
            0,
        );
        runtime.tick();
        assert_eq!(runtime.world_time(), i64::MIN);
    }

    #[test]
    fn sky_subtraction_follows_the_day_cycle() {
        let mut runtime = runtime();
        runtime.world_time = 6_000;
        let noon = runtime.sky(1.0).unwrap();
        assert_eq!(noon.subtraction, 0);
        assert_eq!(noon.factor, 1.0);
        runtime.world_time = 18_000;
        let midnight = runtime.sky(1.0).unwrap();
        assert_eq!(midnight.subtraction, 11);
        assert_eq!(midnight.factor, 0.0);
        assert!(noon.celestial_angle != midnight.celestial_angle);
    }

    #[test]
    fn daylight_factor_is_monotone_non_increasing() {
        let mut previous = 1.0_f32;
        for subtraction in 0..=15 {
            let factor = daylight_factor(subtraction);
            assert!((0.0..=1.0).contains(&factor));
            assert!(factor <= previous, "subtraction {subtraction}");
            previous = factor;
        }
        assert_eq!(daylight_factor(0), 1.0);
        assert_eq!(daylight_factor(11), 0.0);
        assert_eq!(daylight_factor(15), 0.0);
    }

    #[test]
    fn dimension_setter_switches_sky_and_weather_without_resetting_clock() {
        let mut runtime = runtime();
        assert_eq!(runtime.dimension(), 0);
        assert!(runtime.weather_enabled());
        runtime.set_dimension(-1);
        assert_eq!(runtime.dimension(), -1);
        assert!(!runtime.weather_enabled());
        let nether_sky = runtime.sky(1.0).unwrap();
        assert_eq!(nether_sky.subtraction, 11);
        assert_eq!(nether_sky.factor, 0.0);
        assert_eq!(nether_sky.celestial_angle, 0.5);
        // Clock and weather state are not reset by the switch.
        assert_eq!(runtime.world_time(), START_TIME);
        assert_eq!(
            *runtime.state(),
            WeatherState::from_level_data(RAIN_TIME, false, THUNDER_TIME, false)
        );
        runtime.set_dimension(0);
        assert!(runtime.weather_enabled());
        assert_eq!(runtime.sky(1.0).unwrap().subtraction, 0);
    }

    #[test]
    fn invalid_partial_tick_is_rejected_without_changing_state() {
        let runtime = runtime();
        let before = (runtime.world_time(), *runtime.state());
        assert_eq!(runtime.sky(f32::NAN), Err(LightError::InvalidPartialTick));
        assert_eq!(runtime.sky(1.5), Err(LightError::InvalidPartialTick));
        assert_eq!((runtime.world_time(), *runtime.state()), before);
    }
}
