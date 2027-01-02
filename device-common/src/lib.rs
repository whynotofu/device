use anyhow::{Error, Result, anyhow};
#[cfg(feature = "clap")]
use clap::{Subcommand, ValueEnum};
use std::{
    ops::{Add, Sub},
    {fmt, str::FromStr},
};

pub const SOCKET_PATH: &str = "/tmp/device.sock";

pub type UNum = u16;

pub type Packet = [u8; 4];

fn get_packet_value(packet: Packet) -> UNum {
    UNum::from_le_bytes([packet[2], packet[3]])
}

fn pack(p_type: u8, code: u8, value: UNum) -> Packet {
    let value = value.to_le_bytes();
    [p_type, code, value[0], value[1]]
}

#[derive(Copy, Clone)]
#[cfg_attr(feature = "clap", derive(Subcommand))]
pub enum Request {
    #[cfg_attr(feature = "clap", command(subcommand))]
    Get(Get),
    #[cfg_attr(feature = "clap", command(subcommand))]
    Set(Set),
    #[cfg_attr(feature = "clap", command(skip))]
    MonitorMode,
}

impl TryFrom<Packet> for Request {
    type Error = Error;

    fn try_from(packet: Packet) -> Result<Self, Self::Error> {
        match packet[0] {
            1 => Get::try_from(packet).map(Request::Get),
            2 => Set::try_from(packet).map(Request::Set),
            3 => Ok(Request::MonitorMode),
            _ => Err(anyhow!("Unknown request code")),
        }
    }
}

impl Request {
    pub fn to_packet(&self) -> Packet {
        match self {
            Request::Get(get) => get.to_packet(),
            Request::Set(set) => set.to_packet(),
            Request::MonitorMode => pack(3, 0, 0),
        }
    }
}

#[derive(Copy, Clone)]
#[cfg_attr(feature = "clap", derive(Subcommand))]
pub enum Get {
    BatteryCharge,
    BatteryStatus,
    BatteryProtection,
    DisplayBrightness,
    KeyboardBacklight,
    PlatformProfile,
    PlatformProfileChoices,
}

impl TryFrom<Packet> for Get {
    type Error = Error;

    fn try_from(packet: Packet) -> Result<Self, Self::Error> {
        match packet[1] {
            1 => Ok(Get::BatteryCharge),
            2 => Ok(Get::BatteryStatus),
            3 => Ok(Get::BatteryProtection),
            4 => Ok(Get::DisplayBrightness),
            5 => Ok(Get::KeyboardBacklight),
            6 => Ok(Get::PlatformProfile),
            7 => Ok(Get::PlatformProfileChoices),
            _ => Err(anyhow!("Unknown get code")),
        }
    }
}

impl Get {
    pub fn to_packet(&self) -> Packet {
        let code = match self {
            Get::BatteryCharge => 1,
            Get::BatteryStatus => 2,
            Get::BatteryProtection => 3,
            Get::DisplayBrightness => 4,
            Get::KeyboardBacklight => 5,
            Get::PlatformProfile => 6,
            Get::PlatformProfileChoices => 7,
        };
        pack(1, code, 0)
    }
}

#[derive(Copy, Clone)]
#[cfg_attr(feature = "clap", derive(Subcommand))]
pub enum Set {
    BatteryProtection { protection: BatteryProtection },
    DisplayBrightness { brightness: Percentage },
    KeyboardBacklight { backlight: KeyboardBacklight },
    PlatformProfile { profile: PlatformProfile },
}

impl TryFrom<Packet> for Set {
    type Error = Error;

    fn try_from(packet: Packet) -> Result<Self, Self::Error> {
        let value = get_packet_value(packet);

        match packet[1] {
            3 => Ok(Set::BatteryProtection {
                protection: BatteryProtection::from_index(value)?,
            }),
            4 => Ok(Set::DisplayBrightness {
                brightness: Percentage::from(value),
            }),
            5 => Ok(Set::KeyboardBacklight {
                backlight: KeyboardBacklight::from_index(value)?,
            }),
            6 => Ok(Set::PlatformProfile {
                profile: PlatformProfile::from_index(value)?,
            }),
            _ => Err(anyhow!("Unknown set code")),
        }
    }
}

impl Set {
    pub fn to_packet(&self) -> Packet {
        let (code, value) = match self {
            Set::BatteryProtection { protection } => (3, protection.to_index()),
            Set::DisplayBrightness { brightness } => (4, brightness.line_value()),
            Set::KeyboardBacklight { backlight } => (5, backlight.to_index()),
            Set::PlatformProfile { profile } => (6, profile.to_index()),
        };
        pack(2, code, value)
    }
}

#[derive(Copy, Clone, PartialEq)]
pub enum Response {
    Item(Item),
    Done,
    Unavailable,
    MaxClients,
}

impl TryFrom<Packet> for Response {
    type Error = Error;

    fn try_from(packet: Packet) -> Result<Self, Self::Error> {
        match packet[0] {
            1 => Item::try_from(packet).map(Response::Item),
            2 => Ok(Response::Done),
            3 => Ok(Response::Unavailable),
            4 => Ok(Response::MaxClients),
            _ => Err(anyhow!("Unknown response code")),
        }
    }
}

impl Response {
    pub fn to_packet(&self) -> Packet {
        match self {
            Response::Item(item) => item.to_packet(),
            Response::Done => pack(2, 0, 0),
            Response::Unavailable => pack(3, 0, 0),
            Response::MaxClients => pack(4, 0, 0),
        }
    }
}

impl fmt::Display for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Response::Item(item) => item.to_string(),
            Response::Done => "Done".to_string(),
            Response::Unavailable => "Requested value is not available".to_string(),
            Response::MaxClients => "Server max clients limit exceeded".to_string(),
        };
        write!(f, "{}", s)
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Item {
    BatteryCharge(Percentage),
    BatteryStatus(BatteryStatus),
    BatteryProtection(BatteryProtection),
    DisplayBrightness(Percentage),
    KeyboardBacklight(KeyboardBacklight),
    PlatformProfile(PlatformProfile),
    PlatformProfileChoices(PlatformProfileChoices),
}

impl TryFrom<Packet> for Item {
    type Error = Error;

    fn try_from(packet: Packet) -> Result<Self, Self::Error> {
        let value = get_packet_value(packet);

        match packet[1] {
            1 => Ok(Item::BatteryCharge(Percentage::from(value))),
            2 => BatteryStatus::from_index(value).map(Item::BatteryStatus),
            3 => BatteryProtection::from_index(value).map(Item::BatteryProtection),
            4 => Ok(Item::DisplayBrightness(Percentage::from(value))),
            5 => KeyboardBacklight::from_index(value).map(Item::KeyboardBacklight),
            6 => PlatformProfile::from_index(value).map(Item::PlatformProfile),
            7 => Ok(Item::PlatformProfileChoices(PlatformProfileChoices::from(value))),
            _ => Err(anyhow!("Unknown item code")),
        }
    }
}

impl Item {
    pub fn to_packet(self) -> Packet {
        let (code, value) = match self {
            Item::BatteryCharge(charge) => (1, charge.line_value()),
            Item::BatteryStatus(status) => (2, status.to_index()),
            Item::BatteryProtection(protection) => (3, protection.to_index()),
            Item::DisplayBrightness(brightness) => (4, brightness.line_value()),
            Item::KeyboardBacklight(backlight) => (5, backlight.to_index()),
            Item::PlatformProfile(profile) => (6, profile.to_index()),
            Item::PlatformProfileChoices(choices) => (7, choices.list()),
        };
        pack(1, code, value)
    }
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Item::BatteryCharge(charge) => format!("battery_charge = {}", charge),
            Item::BatteryStatus(status) => format!("battery_status = {}", status.to_str()),
            Item::BatteryProtection(protection) => format!("battery_protection = {}", protection.to_str()),
            Item::DisplayBrightness(brightness) => format!("display_brightness = {}", brightness),
            Item::KeyboardBacklight(backlight) => format!("keyboard_backlight = {}", backlight.to_str()),
            Item::PlatformProfile(profile) => format!("platform_profile = {}", profile.to_str()),
            Item::PlatformProfileChoices(choices) => format!("platform_profile_choices = {}", choices),
        };
        write!(f, "{}", s)
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Percentage {
    value: f32,
}

impl Add<f32> for Percentage {
    type Output = Self;

    fn add(mut self, value: f32) -> Self {
        self.value = self.value.add(value).clamp(0.0, Self::MAX);
        self
    }
}

impl Sub<f32> for Percentage {
    type Output = Self;

    fn sub(mut self, value: f32) -> Self {
        self.value = self.value.sub(value).clamp(0.0, Self::MAX);
        self
    }
}

impl Percentage {
    pub const MAX: f32 = 100.0;

    pub fn new(value: f32) -> Self {
        let value = (value.clamp(0.0, Self::MAX) * 1000.0) as u32;
        Self {
            value: (if value % 10 < 5 { value } else { value + 10 } / 10) as f32 / 100.0,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn normalized(&self) -> f32 {
        self.value / Self::MAX
    }

    pub fn min(mut self, n: f32) -> Self {
        self.value = self.value.min(n).clamp(0.0, Self::MAX);
        self
    }

    pub fn max(mut self, n: f32) -> Self {
        self.value = self.value.max(n).clamp(0.0, Self::MAX);
        self
    }

    pub fn line_value(&self) -> UNum {
        (self.value * 100.0) as UNum
    }
}

impl From<UNum> for Percentage {
    fn from(value: UNum) -> Self {
        Self {
            value: value.clamp(0, 10000) as f32 / 100.0,
        }
    }
}

impl From<f32> for Percentage {
    fn from(value: f32) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for Percentage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.2}", self.value)
    }
}

impl FromStr for Percentage {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Ok(value) = s.parse::<f32>() {
            Ok(Self::from(value))
        } else {
            Err(anyhow!("Percentage: Failed to parse float"))
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum BatteryStatus {
    Inactive,
    Charging,
    Discharging,
}

impl EnumFeaturePack for BatteryStatus {
    const NAME: &'static str = "Battery Status";

    const ITEMS: &'static [(Self, &'static str)] = &[
        (BatteryStatus::Inactive, "inactive"),
        (BatteryStatus::Charging, "charging"),
        (BatteryStatus::Discharging, "discharging"),
    ];
}

impl fmt::Display for BatteryStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.display_string(f)
    }
}

#[derive(Debug, Default, Copy, Clone, PartialEq)]
#[cfg_attr(feature = "clap", derive(ValueEnum))]
pub enum BatteryProtection {
    Off,
    #[default]
    On,
    Stationary,
}

impl EnumFeaturePack for BatteryProtection {
    const NAME: &'static str = "Battery Protection";

    const ITEMS: &'static [(Self, &'static str)] = &[
        (BatteryProtection::Off, "off"),
        (BatteryProtection::On, "on"),
        (BatteryProtection::Stationary, "stationary"),
    ];
}

impl fmt::Display for BatteryProtection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.display_string(f)
    }
}

impl FromStr for BatteryProtection {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        BatteryProtection::try_from_str(s)
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum KeyboardBacklight {
    Off,
    Low,
    Medium,
    Max,
}

impl EnumFeaturePack for KeyboardBacklight {
    const NAME: &'static str = "Keyboard Backlight";

    const ITEMS: &'static [(Self, &'static str)] = &[
        (KeyboardBacklight::Off, "off"),
        (KeyboardBacklight::Low, "low"),
        (KeyboardBacklight::Medium, "medium"),
        (KeyboardBacklight::Max, "max"),
    ];
}

impl fmt::Display for KeyboardBacklight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.display_string(f)
    }
}

impl FromStr for KeyboardBacklight {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        KeyboardBacklight::try_from_str(s)
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum PlatformProfile {
    LowPower,
    Cool,
    Quiet,
    Balanced,
    BalancedPerformance,
    Performance,
    MaxPower,
    Custom,
}

impl EnumFeaturePack for PlatformProfile {
    const NAME: &'static str = "Platform Profile";

    const ITEMS: &'static [(Self, &'static str)] = &[
        (PlatformProfile::LowPower, "low-power"),
        (PlatformProfile::Cool, "cool"),
        (PlatformProfile::Quiet, "quiet"),
        (PlatformProfile::Balanced, "balanced"),
        (PlatformProfile::BalancedPerformance, "balanced-performance"),
        (PlatformProfile::Performance, "performance"),
        (PlatformProfile::MaxPower, "max-power"),
        (PlatformProfile::Custom, "custom"),
    ];
}

impl fmt::Display for PlatformProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.display_string(f)
    }
}

impl FromStr for PlatformProfile {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        PlatformProfile::try_from_str(s)
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct PlatformProfileChoices {
    list: UNum,
}

impl PlatformProfileChoices {
    pub fn first(&self) -> Option<PlatformProfile> {
        self.first_from(1, true, false)
    }

    pub fn last(&self) -> Option<PlatformProfile> {
        self.first_from(PlatformProfile::ITEMS.len() as UNum, true, true)
    }

    pub fn previous(&self, profile: PlatformProfile) -> Option<PlatformProfile> {
        self.first_from(profile.to_index(), false, true)
    }

    pub fn previous_cyclic(&self, profile: PlatformProfile) -> Option<PlatformProfile> {
        let previous = self.previous(profile);
        if previous.is_some() { previous } else { self.last() }
    }

    pub fn next(&self, profile: PlatformProfile) -> Option<PlatformProfile> {
        self.first_from(profile.to_index(), false, false)
    }

    pub fn next_cyclic(&self, profile: PlatformProfile) -> Option<PlatformProfile> {
        let next = self.next(profile);
        if next.is_some() { next } else { self.first() }
    }

    fn first_from(&self, index: UNum, inclusive: bool, reverse: bool) -> Option<PlatformProfile> {
        let step = if reverse { -1 } else { 1 };
        let mut index = if inclusive { index as i8 } else { index as i8 + step } - 1;
        while (0..(PlatformProfile::ITEMS.len() as i8)).contains(&index) {
            if self.list & ((1 as UNum) << index) > 0 {
                return PlatformProfile::ITEMS.get(index as usize).map(|(item, _)| *item);
            }
            index += step;
        }
        None
    }

    pub fn contains(&self, profile: PlatformProfile) -> bool {
        self.list & ((1 as UNum) << (profile.to_index() - 1)) > 0
    }

    pub fn count(&self) -> usize {
        let mut count = 0;
        for i in 0..PlatformProfile::ITEMS.len() {
            if self.list & ((1 as UNum) << i) > 0 {
                count += 1;
            }
        }
        count
    }

    fn list(&self) -> UNum {
        self.list
    }
}

impl fmt::Display for PlatformProfileChoices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        write!(f, "[")?;
        for i in 0..PlatformProfile::ITEMS.len() {
            if self.list & ((1 as UNum) << i) > 0
                && let Result::Ok(profile) = PlatformProfile::from_index((i as UNum) + 1)
            {
                if first {
                    first = false;
                } else {
                    write!(f, ", ")?;
                }
                write!(f, "\"{}\"", profile.to_str())?;
            }
        }
        write!(f, "]")
    }
}

impl From<UNum> for PlatformProfileChoices {
    fn from(list: UNum) -> Self {
        Self { list }
    }
}

pub trait EnumFeaturePack: 'static + Sized + PartialEq + Clone {
    const ITEMS: &'static [(Self, &'static str)];
    const NAME: &'static str;

    fn to_index(&self) -> UNum {
        Self::ITEMS.iter().position(|(item, _)| item == self).unwrap() as UNum + 1
    }

    fn from_index(index: UNum) -> Result<Self, Error> {
        if let Some((item, _)) = Self::ITEMS.get((index - 1) as usize) {
            Ok(item.clone())
        } else {
            Err(anyhow!("{}: Index out of bounds", Self::NAME))
        }
    }

    fn to_str(&self) -> &'static str {
        Self::ITEMS.iter().find(|(item, _)| item == self).map(|(_, name)| *name).unwrap()
    }

    fn try_from_str(s: &str) -> Result<Self, Error> {
        if let Some((item, _)) = Self::ITEMS.iter().find(|(_, name)| *name == s) {
            Ok(item.clone())
        } else {
            Err(anyhow!("{}: Item not found", Self::NAME))
        }
    }

    fn display_string(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, word) in self.to_str().split('-').enumerate() {
            if i > 0 {
                write!(f, " ")?;
            }
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                for c in first.to_uppercase() {
                    write!(f, "{c}")?;
                }
                write!(f, "{}", chars.as_str())?;
            }
        }
        Ok(())
    }

    fn first() -> Self {
        Self::ITEMS.first().map(|(item, _)| item.clone()).unwrap()
    }

    fn last() -> Self {
        Self::ITEMS.last().map(|(item, _)| item.clone()).unwrap()
    }

    fn previous(&self) -> Option<Self> {
        Self::from_index(self.to_index().saturating_sub(1)).ok()
    }

    fn previous_cyclic(&self) -> Self {
        self.previous().unwrap_or(Self::last())
    }

    fn next(&self) -> Option<Self> {
        Self::from_index(self.to_index().saturating_add(1)).ok()
    }

    fn next_cyclic(&self) -> Self {
        self.next().unwrap_or(Self::first())
    }
}
