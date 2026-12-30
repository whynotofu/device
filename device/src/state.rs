use crate::{
    file_var::{FileVariable, Mode},
    stack_string::StackString,
    wrappers::FilePath,
};
use device_common::{BatteryProtection, EnumFeaturePack, KeyboardBacklight, Percentage, PlatformProfile};
use std::{fmt::Write, str::FromStr};

const STATE_FILE: &str = "/var/lib/device.state";

type StateString = StackString<256>;

pub struct StateManager {
    state_file: FileVariable<StateString>,
    state_on_file: State,
}

impl StateManager {
    pub fn init() -> StateManager {
        let state_file = FileVariable::<StateString>::new(&FilePath::from(STATE_FILE), Mode::Create);
        if !state_file.lock() {
            eprintln!("Another instance of this process is already running!");
            std::process::exit(1);
        }
        let state_on_file = State::from(&state_file.get());
        Self {
            state_file,
            state_on_file,
        }
    }

    pub fn get_state_on_file(&self) -> &State {
        &self.state_on_file
    }

    pub fn sync(&self, current_state: &State) {
        if self.state_on_file != *current_state {
            self.state_file.set(&StateString::from(current_state));
        }
    }
}

#[derive(Copy, Clone, PartialEq, Default)]
pub struct State {
    pub battery_protection: Option<BatteryProtection>,
    pub drop_threshold: Option<bool>,
    pub display_brightness: Option<Percentage>,
    pub keyboard_backlight: Option<KeyboardBacklight>,
    pub platform_profile: Option<PlatformProfile>,
}

impl From<&StateString> for State {
    fn from(s: &StateString) -> Self {
        let mut state = State::default();
        for line in s.as_str().split('\n') {
            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim();
                let value = value.trim();
                match key {
                    "battery_protection" => {
                        state.battery_protection = BatteryProtection::try_from_str(value).ok();
                    }
                    "drop_threshold" => {
                        state.drop_threshold = match value {
                            "true" => Some(true),
                            "false" => Some(false),
                            _ => None,
                        };
                    }
                    "display_brightness" => {
                        state.display_brightness = Percentage::from_str(value).ok();
                    }
                    "keyboard_backlight" => {
                        state.keyboard_backlight = KeyboardBacklight::try_from_str(value).ok();
                    }
                    "platform_profile" => {
                        state.platform_profile = PlatformProfile::try_from_str(value).ok();
                    }
                    _ => {}
                }
            }
        }
        state
    }
}

impl From<&State> for StateString {
    fn from(state: &State) -> Self {
        let mut s = StateString::new();
        if let Some(battery_protection) = state.battery_protection {
            writeln!(s, "battery_protection = {}", battery_protection.to_str()).unwrap();
        };
        if let Some(drop_threshold) = state.drop_threshold {
            writeln!(s, "drop_threshold = {}", if drop_threshold { "true" } else { "false" }).unwrap();
        };
        if let Some(display_brightness) = state.display_brightness {
            writeln!(s, "display_brightness = {}", display_brightness.to_string().as_str()).unwrap();
        };
        if let Some(keyboard_backlight) = state.keyboard_backlight {
            writeln!(s, "keyboard_backlight = {}", keyboard_backlight.to_str()).unwrap();
        };
        if let Some(platform_profile) = state.platform_profile {
            writeln!(s, "platform_profile = {}", platform_profile.to_string().as_str()).unwrap();
        };
        s
    }
}
