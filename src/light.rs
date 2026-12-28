//! Decides what the LED should show. No I/O happens here.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::config::{Colour, Config, Shade, Step};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Led {
    /// The firmware is in control.
    Auto,
    Off,
    On(Colour),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    Charging,
    Discharging,
    /// Full, or plugged in without charging.
    Idle,
}

#[derive(Clone, Copy, Debug)]
pub struct Power {
    pub percent: u8,
    pub charge: Charge,
    pub plugged_in: bool,
    pub lid_closed: bool,
}

pub struct Light {
    config: Config,
    led: Led,
    level: Option<usize>,
    plugged_in: Option<bool>,
    asleep: bool,
    lid_closed: bool,
    /// A fingerprint prompt is waiting for a finger.
    waiting: bool,
    showing_result: bool,
    steps: VecDeque<Step>,
    deadline: Option<Instant>,
}

impl Light {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            led: Led::Auto,
            level: None,
            plugged_in: None,
            asleep: false,
            lid_closed: false,
            waiting: false,
            showing_result: false,
            steps: VecDeque::new(),
            deadline: None,
        }
    }

    /// What the LED should show now.
    pub fn led(&self) -> Led {
        self.led
    }

    /// When to call [`Light::step`] next.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn power(&mut self, power: Power) {
        let level = self.next_level(power.percent, power.charge);
        let was_level = self.level.replace(level);
        let was_plugged_in = self.plugged_in.replace(power.plugged_in);
        // No level yet means we just started or woke up.
        if self.lid_closed != power.lid_closed || was_level.is_none() {
            self.lid_closed = power.lid_closed;
            self.finish();
        }
        if self.waiting || self.showing_result {
            // Fingerprint feedback outranks everything below.
        } else if was_plugged_in == Some(false) && power.plugged_in {
            self.play(self.config.animations.charger_connected.clone());
        } else if was_level.is_some_and(|l| l > 0) && level == 0 {
            self.play(self.config.animations.battery_low.clone());
        } else if self.deadline.is_none() {
            self.finish();
        }
    }

    pub fn finger_needed(&mut self, needed: bool) {
        if self.waiting == needed {
            return;
        }
        self.waiting = needed;
        if self.showing_result {
            return; // step() picks up the new prompt afterwards
        }
        if needed {
            self.finish();
        } else {
            // Replaced at once if a result follows.
            self.play(vec![(Shade::Colour(Colour::White), 300)]);
        }
    }

    pub fn fingerprint_result(&mut self, matched: bool) {
        self.waiting = false;
        let animations = &self.config.animations;
        self.play(if matched {
            animations.fingerprint_match.clone()
        } else {
            animations.fingerprint_no_match.clone()
        });
        self.showing_result = self.deadline.is_some();
    }

    pub fn sleep(&mut self) {
        self.asleep = true;
        self.finish();
    }

    /// Follow this with [`Light::power`].
    pub fn wake(&mut self) {
        self.asleep = false;
        // The battery may have moved either way while asleep.
        self.level = None;
        self.plugged_in = None;
    }

    /// Moves to the next animation step.
    pub fn step(&mut self) {
        if self.steps.is_empty() {
            self.finish();
        } else {
            self.show_next();
        }
    }

    /// Colours only move in the direction the battery is heading, so a reading
    /// that wobbles around a threshold cannot make the light flicker.
    fn next_level(&self, percent: u8, charge: Charge) -> usize {
        let levels = &self.config.levels;
        let new = levels
            .iter()
            .rposition(|(low, _)| percent >= *low)
            .unwrap_or(0);
        match (self.level, charge) {
            (Some(old), Charge::Charging) => old.max(new),
            (Some(old), Charge::Discharging) => old.min(new),
            _ => new,
        }
    }

    fn battery(&self) -> Led {
        self.level
            .map_or(Led::Auto, |l| Led::On(self.config.levels[l].1))
    }

    fn play(&mut self, steps: Vec<Step>) {
        self.showing_result = false;
        if steps.is_empty() {
            self.finish();
        } else {
            self.steps = steps.into();
            self.show_next();
        }
    }

    /// Ends any animation and settles on what should show without one.
    fn finish(&mut self) {
        self.steps.clear();
        self.deadline = None;
        self.showing_result = false;
        self.led = self.battery();
        if self.waiting {
            self.steps = self.config.animations.fingerprint_wait.clone().into();
        }
        self.show_next();
    }

    fn show_next(&mut self) {
        if self.asleep || self.lid_closed {
            self.steps.clear();
            self.deadline = None;
            self.led = Led::Auto;
        } else if let Some((shade, ms)) = self.steps.pop_front() {
            self.led = match shade {
                Shade::Off => Led::Off,
                Shade::Battery => self.battery(),
                Shade::Colour(colour) => Led::On(colour),
            };
            self.deadline = Some(Instant::now() + Duration::from_millis(ms));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Colour::{Green, Red, White, Yellow};

    const ON_BATTERY: Power = Power {
        percent: 60,
        charge: Charge::Discharging,
        plugged_in: false,
        lid_closed: false,
    };
    const CHARGING: Power = Power {
        charge: Charge::Charging,
        plugged_in: true,
        ..ON_BATTERY
    };

    fn started(power: Power) -> Light {
        let mut light = Light::new(Config::default());
        light.power(power);
        light
    }

    /// Runs the current animation and returns everything shown, up to `limit` steps.
    fn run(light: &mut Light, limit: usize) -> Vec<Led> {
        let mut shown = vec![light.led()];
        while light.deadline().is_some() && shown.len() < limit {
            light.step();
            shown.push(light.led());
        }
        shown
    }

    const FLASH_RED: [Led; 7] = [
        Led::On(Red),
        Led::Off,
        Led::On(Red),
        Led::Off,
        Led::On(Red),
        Led::Off,
        Led::On(White),
    ];

    #[test]
    fn thresholds() {
        for (percent, want) in [
            (0, Red),
            (19, Red),
            (20, Yellow),
            (49, Yellow),
            (50, Green),
            (89, Green),
            (90, White),
            (100, White),
        ] {
            let light = started(Power {
                percent,
                ..ON_BATTERY
            });
            assert_eq!(light.led(), Led::On(want), "{percent}%");
            assert!(light.deadline().is_none(), "starting up is quiet");
        }
    }

    #[test]
    fn colours_follow_the_battery_without_flicker() {
        for (from, to, charge, want) in [
            (89, 90, Charge::Discharging, Green),
            (90, 89, Charge::Charging, White),
            (90, 89, Charge::Discharging, Green),
            (89, 90, Charge::Charging, White),
            (90, 89, Charge::Idle, Green),
        ] {
            let mut light = started(Power {
                percent: from,
                charge,
                ..ON_BATTERY
            });
            light.power(Power {
                percent: to,
                charge,
                ..ON_BATTERY
            });
            assert_eq!(light.led(), Led::On(want), "{from} to {to} {charge:?}");
        }
    }

    #[test]
    fn plugging_in_blinks_then_settles() {
        let mut light = started(ON_BATTERY);
        light.power(CHARGING);
        let green = Led::On(Green);
        assert_eq!(
            run(&mut light, 9),
            [green, Led::Off, green, Led::Off, green]
        );
        light.power(ON_BATTERY);
        assert!(light.deadline().is_none(), "unplugging is quiet");
    }

    #[test]
    fn low_battery_pulses_once() {
        let mut light = started(Power {
            percent: 20,
            ..ON_BATTERY
        });
        light.power(Power {
            percent: 19,
            ..ON_BATTERY
        });
        assert_eq!(
            run(&mut light, 9),
            FLASH_RED[..6]
                .iter()
                .copied()
                .chain([Led::On(Red)])
                .collect::<Vec<_>>()
        );
        light.power(Power {
            percent: 18,
            ..ON_BATTERY
        });
        assert!(light.deadline().is_none());
    }

    #[test]
    fn animation_survives_a_battery_reading() {
        let mut light = started(ON_BATTERY);
        light.power(CHARGING);
        light.step();
        light.power(CHARGING);
        assert_eq!(light.led(), Led::Off);
    }

    #[test]
    fn prompt_winks_until_the_result() {
        let mut light = started(ON_BATTERY);
        light.finger_needed(true);
        let white = Led::On(White);
        assert_eq!(
            run(&mut light, 6),
            [white, Led::Off, white, Led::Off, white, Led::Off]
        );
        light.power(CHARGING);
        assert_eq!(light.led(), Led::Off, "charger does not interrupt a prompt");
        light.finger_needed(false);
        light.fingerprint_result(true);
        assert_eq!(run(&mut light, 9), [Led::On(Green), white, Led::On(Green)]);
    }

    #[test]
    fn result_finishes_before_the_next_wink() {
        let mut light = started(ON_BATTERY);
        light.finger_needed(true);
        light.finger_needed(false);
        light.fingerprint_result(false);
        light.finger_needed(true);
        light.power(CHARGING);
        assert_eq!(run(&mut light, 7), FLASH_RED);
        light.step();
        assert_eq!(
            run(&mut light, 3),
            [Led::On(White), Led::Off, Led::On(White)]
        );
        light.finger_needed(false);
        assert_eq!(run(&mut light, 9), [Led::On(White), Led::On(Green)]);
    }

    #[test]
    fn closed_lid_belongs_to_the_firmware() {
        let mut light = started(ON_BATTERY);
        light.finger_needed(true);
        light.power(Power {
            lid_closed: true,
            ..ON_BATTERY
        });
        assert_eq!((light.led(), light.deadline()), (Led::Auto, None));
        light.fingerprint_result(false);
        assert_eq!((light.led(), light.deadline()), (Led::Auto, None));
        light.finger_needed(true);
        assert_eq!((light.led(), light.deadline()), (Led::Auto, None));
        light.power(ON_BATTERY);
        assert_eq!(light.led(), Led::On(White), "wink resumes when opened");
        assert!(light.deadline().is_some());
    }

    #[test]
    fn sleep_hands_back_and_waking_rereads() {
        let mut light = started(ON_BATTERY);
        light.sleep();
        assert_eq!((light.led(), light.deadline()), (Led::Auto, None));
        light.power(ON_BATTERY);
        assert_eq!(light.led(), Led::Auto);
        light.wake();
        // Charged while asleep, then unplugged.
        light.power(Power {
            percent: 95,
            ..ON_BATTERY
        });
        assert_eq!((light.led(), light.deadline()), (Led::On(White), None));
    }

    /// The lock screen can ask for a finger just before we hear about sleeping,
    /// or just before we hear about waking (when the lid is opened).
    #[test]
    fn prompt_around_sleep_winks_after_waking() {
        for prompt_before_sleep in [true, false] {
            let mut light = started(ON_BATTERY);
            if prompt_before_sleep {
                light.finger_needed(true);
            }
            light.sleep();
            light.finger_needed(true);
            assert_eq!((light.led(), light.deadline()), (Led::Auto, None));
            light.wake();
            light.power(ON_BATTERY);
            assert_eq!(
                run(&mut light, 3),
                [Led::On(White), Led::Off, Led::On(White)],
                "prompt before sleep: {prompt_before_sleep}"
            );
        }
    }

    #[test]
    fn disabled_animations_are_skipped() {
        let mut config = Config::default();
        config.animations.fingerprint_wait.clear();
        config.animations.fingerprint_no_match.clear();
        let mut light = Light::new(config);
        light.power(ON_BATTERY);
        light.finger_needed(true);
        assert_eq!((light.led(), light.deadline()), (Led::On(Green), None));
        light.fingerprint_result(false);
        assert_eq!((light.led(), light.deadline()), (Led::On(Green), None));
    }
}
