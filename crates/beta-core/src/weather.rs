use crate::java_random::JavaRandom;

/// Transient Beta 1.7.3 Overworld weather state.
///
/// LevelData persists the two booleans and timers; it does not persist either
/// intensity. Construct from LevelData with zero intensities after world load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherState {
    pub raining: bool,
    pub rain_time: i32,
    pub thundering: bool,
    pub thunder_time: i32,
    /// Previous/current rain intensity used by native interpolation.
    pub previous_rain: f32,
    pub rain: f32,
    /// Previous/current thunder intensity used by native interpolation.
    pub previous_thunder: f32,
    pub thunder: f32,
    /// Native transient lightning-flash countdown (`fd.m`), not saved in level.dat.
    pub flash_time: i32,
}

impl WeatherState {
    #[must_use]
    pub const fn from_level_data(
        rain_time: i32,
        raining: bool,
        thunder_time: i32,
        thundering: bool,
    ) -> Self {
        Self {
            raining,
            rain_time,
            thundering,
            thunder_time,
            previous_rain: 0.0,
            rain: 0.0,
            previous_thunder: 0.0,
            thunder: 0.0,
            flash_time: 0,
        }
    }

    /// Apply one native weather update. `weather_enabled=false` models the
    /// Nether provider, which exits before touching timers, intensities or RNG.
    pub fn tick(&mut self, weather_enabled: bool, rng: &mut JavaRandom) {
        if !weather_enabled {
            return;
        }

        if self.flash_time > 0 {
            self.flash_time -= 1;
        }

        // fd.m updates thunder before rain; both consume the same world RNG.
        countdown(
            &mut self.thunder_time,
            &mut self.thundering,
            rng,
            12_000,
            168_000,
            3_600,
        );
        countdown(
            &mut self.rain_time,
            &mut self.raining,
            rng,
            12_000,
            168_000,
            12_000,
        );

        self.previous_rain = self.rain;
        self.rain = intensity_step(self.rain, self.raining);
        self.previous_thunder = self.thunder;
        self.thunder = intensity_step(self.thunder, self.thundering);
    }

    /// Native `fd.C()` checks `g(1.0) > 0.2`; at interpolation 1 this is current rain.
    #[must_use]
    pub fn rain_intensity_enables_precipitation(self) -> bool {
        self.precipitation_at(1.0)
    }

    /// Native `fd.B()` checks `f(1.0) > 0.9`; `f(t)` is interpolated thunder
    /// multiplied by interpolated rain.
    #[must_use]
    pub fn thunder_intensity_enables_lightning(self) -> bool {
        self.lightning_at(1.0)
    }

    /// Native `fd.C()` at a render partial tick (rain interpolation > 0.2).
    #[must_use]
    pub fn precipitation_at(self, partial_tick: f32) -> bool {
        f64::from(self.rain_at(partial_tick)) > 0.2_f64
    }

    /// Native `fd.B()` at a render partial tick (rain × thunder > 0.9).
    #[must_use]
    pub fn lightning_at(self, partial_tick: f32) -> bool {
        f64::from(self.thunder_product_at(partial_tick)) > 0.9_f64
    }

    /// Native `fd.g(partial_tick)` interpolation of rain intensity.
    #[must_use]
    pub fn rain_at(self, partial_tick: f32) -> f32 {
        self.previous_rain + (self.rain - self.previous_rain) * partial_tick
    }

    /// Interpolated thunder intensity before `fd.f` multiplies by rain.
    #[must_use]
    pub fn thunder_at(self, partial_tick: f32) -> f32 {
        self.previous_thunder + (self.thunder - self.previous_thunder) * partial_tick
    }

    /// Native `fd.f(partial_tick)`: interpolated thunder multiplied by rain.
    #[must_use]
    pub fn thunder_product_at(self, partial_tick: f32) -> f32 {
        self.thunder_at(partial_tick) * self.rain_at(partial_tick)
    }
}

fn countdown(
    timer: &mut i32,
    active: &mut bool,
    rng: &mut JavaRandom,
    active_bound: i32,
    inactive_bound: i32,
    active_base: i32,
) {
    if *timer <= 0 {
        let (base, bound) = if *active {
            (active_base, active_bound)
        } else {
            (12_000, inactive_bound)
        };
        *timer = base
            + rng
                .next_int_bound(bound)
                .expect("positive native weather timer bound");
    } else {
        *timer -= 1;
        if *timer == 0 {
            *active = !*active;
        }
    }
}

fn intensity_step(current: f32, active: bool) -> f32 {
    // Original bytecode widens the f32 to f64, adds/subtracts double 0.01,
    // then narrows back to f32 before clamping.
    let delta = if active { 0.01_f64 } else { -0.01_f64 };
    let stepped = (f64::from(current) + delta) as f32;
    stepped.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f32_from_bits(value: &str) -> f32 {
        f32::from_bits(value.parse::<u32>().unwrap())
    }

    #[test]
    fn all_native_weather_ticks_match_order_timers_intensities_and_rng() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/weather_tick/native.tsv")
            .lines()
            .filter(|line| !line.starts_with('#') && line.split('\t').count() == 19)
        {
            let f: Vec<_> = row.split('\t').collect();
            assert_eq!(f.len(), 19, "{row}");
            let start_rain = f[0].parse::<bool>().unwrap();
            let start_rain_time = f[1].parse::<i32>().unwrap();
            let start_thunder = f[2].parse::<bool>().unwrap();
            let start_thunder_time = f[3].parse::<i32>().unwrap();
            let seed = f[4].parse::<i64>().unwrap();
            let rain_intensity = f32_from_bits(f[5]);
            let thunder_intensity = f32_from_bits(f[6]);
            let start_flash = f[7].parse::<i32>().unwrap();
            let weather_enabled = !f[8].parse::<bool>().unwrap();

            let mut state = WeatherState::from_level_data(
                start_rain_time,
                start_rain,
                start_thunder_time,
                start_thunder,
            );
            state.rain = rain_intensity;
            state.thunder = thunder_intensity;
            state.flash_time = start_flash;
            let mut rng = JavaRandom::new(seed);
            state.tick(weather_enabled, &mut rng);

            assert_eq!(state.raining, f[9].parse::<bool>().unwrap(), "{row}");
            assert_eq!(state.rain_time, f[10].parse::<i32>().unwrap(), "{row}");
            assert_eq!(state.thundering, f[11].parse::<bool>().unwrap(), "{row}");
            assert_eq!(state.thunder_time, f[12].parse::<i32>().unwrap(), "{row}");
            assert_eq!(state.flash_time, f[13].parse::<i32>().unwrap(), "{row}");
            assert_eq!(
                state.previous_rain.to_bits(),
                f[14].parse::<u32>().unwrap(),
                "{row}"
            );
            assert_eq!(state.rain.to_bits(), f[15].parse::<u32>().unwrap(), "{row}");
            assert_eq!(
                state.previous_thunder.to_bits(),
                f[16].parse::<u32>().unwrap(),
                "{row}"
            );
            assert_eq!(
                state.thunder.to_bits(),
                f[17].parse::<u32>().unwrap(),
                "{row}"
            );
            assert_eq!(rng.next_int(), f[18].parse::<i32>().unwrap(), "{row}");
            cases += 1;
        }
        assert_eq!(cases, 5_185);
    }

    #[test]
    fn level_data_load_starts_transient_intensities_at_zero() {
        let state = WeatherState::from_level_data(200, true, 300, false);
        assert_eq!(state.rain.to_bits(), 0);
        assert_eq!(state.thunder.to_bits(), 0);
        assert!(!state.rain_intensity_enables_precipitation());
    }

    #[test]
    fn native_rain_and_lightning_gates_match_interpolation_fixture() {
        let mut cases = 0;
        for row in include_str!("../../../tests/fixtures/weather_tick/query-native.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let f: Vec<_> = row.split('\t').collect();
            assert_eq!(f.len(), 11, "{row}");
            let mut state = WeatherState::from_level_data(0, false, 0, false);
            state.previous_rain = f32::from_bits(f[0].parse().unwrap());
            state.rain = f32::from_bits(f[1].parse().unwrap());
            state.previous_thunder = f32::from_bits(f[2].parse().unwrap());
            state.thunder = f32::from_bits(f[3].parse().unwrap());
            let partial = f32::from_bits(f[4].parse().unwrap());
            assert_eq!(
                state.rain_at(partial).to_bits(),
                f[5].parse::<u32>().unwrap(),
                "{row}"
            );
            assert_eq!(
                state.thunder_product_at(partial).to_bits(),
                f[6].parse::<u32>().unwrap(),
                "{row}"
            );
            assert_eq!(
                state.precipitation_at(partial),
                f[7].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                state.lightning_at(partial),
                f[8].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                state.rain_intensity_enables_precipitation(),
                f[9].parse::<bool>().unwrap(),
                "{row}"
            );
            assert_eq!(
                state.thunder_intensity_enables_lightning(),
                f[10].parse::<bool>().unwrap(),
                "{row}"
            );
            cases += 1;
        }
        assert_eq!(cases, 3_888);
    }
}
