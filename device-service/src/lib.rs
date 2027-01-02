use anyhow::{Context, Result, anyhow};
pub use device_common::{
    BatteryProtection, BatteryStatus, EnumFeaturePack, KeyboardBacklight, Percentage, PlatformProfile, PlatformProfileChoices,
};
use device_common::{Item, Packet, Request, Response, SOCKET_PATH, Set};
use log::warn;
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    sync::mpsc::{Receiver, Sender, channel},
};
use tokio_stream::wrappers::ReceiverStream;

#[derive(Default)]
pub struct DeviceService {
    battery_charge: Option<Percentage>,
    battery_status: Option<BatteryStatus>,
    battery_protection: Option<BatteryProtection>,
    display_brightness: Option<Percentage>,
    keyboard_backlight: Option<KeyboardBacklight>,
    platform_profile: Option<PlatformProfile>,
    platform_profile_choices: Option<PlatformProfileChoices>,
    set_sender: Option<Sender<Set>>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Connected(Sender<Set>),
    Set(Item),
    Disconnected,
}

impl DeviceService {
    pub fn get_battery_info(&self) -> Option<(Percentage, BatteryStatus)> {
        self.battery_charge.zip(self.battery_status)
    }

    pub fn get_battery_protection(&self) -> Option<BatteryProtection> {
        self.battery_protection
    }

    pub fn set_battery_protection(&self, protection: BatteryProtection) {
        self.set_request(Set::BatteryProtection { protection });
    }

    pub fn get_display_brightness(&self) -> Option<Percentage> {
        self.display_brightness
    }

    pub fn set_display_brightness(&self, brightness: Percentage) {
        self.set_request(Set::DisplayBrightness { brightness });
    }

    pub fn get_keyboard_backlight(&self) -> Option<KeyboardBacklight> {
        self.keyboard_backlight
    }

    pub fn set_keyboard_backlight(&self, backlight: KeyboardBacklight) {
        self.set_request(Set::KeyboardBacklight { backlight });
    }

    pub fn get_platform_profile(&self) -> Option<PlatformProfile> {
        self.platform_profile
    }

    pub fn set_platform_profile(&self, profile: PlatformProfile) {
        self.set_request(Set::PlatformProfile { profile });
    }

    pub fn get_platform_profile_package(&self) -> Option<(PlatformProfileChoices, PlatformProfile)> {
        self.platform_profile_choices.zip(self.platform_profile)
    }

    fn set_request(&self, set: Set) {
        if let Some(set_sender) = &self.set_sender {
            if let Err(e) = set_sender.try_send(set) {
                warn!("set_request: {}", e);
            }
        } else {
            warn!("set_request: not connected");
        }
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::Connected(set_sender) => self.set_sender = Some(set_sender),
            Message::Set(item) => match item {
                Item::BatteryCharge(charge) => self.battery_charge = Some(charge),
                Item::BatteryStatus(status) => self.battery_status = Some(status),
                Item::BatteryProtection(protection) => self.battery_protection = Some(protection),
                Item::DisplayBrightness(brightness) => self.display_brightness = Some(brightness),
                Item::KeyboardBacklight(backlight) => self.keyboard_backlight = Some(backlight),
                Item::PlatformProfile(profile) => self.platform_profile = Some(profile),
                Item::PlatformProfileChoices(choices) => self.platform_profile_choices = Some(choices),
            },
            Message::Disconnected => *self = Self::default(),
        }
    }

    pub fn run() -> ReceiverStream<Message> {
        let (sender, receiver) = channel::<Message>(100);

        tokio::spawn(async move {
            let mut attempt = 1;

            loop {
                if let Err(e) = Self::connect(&sender, &mut attempt).await {
                    warn!("{e}");
                }

                if attempt <= 10 {
                    tokio::time::sleep(Duration::from_secs(1u64 << attempt.saturating_sub(1))).await;
                    attempt += 1;
                } else {
                    break;
                }
            }
        });

        ReceiverStream::new(receiver)
    }

    async fn connect(sender: &Sender<Message>, attempt: &mut usize) -> Result<()> {
        let mut stream = match UnixStream::connect(SOCKET_PATH).await {
            Ok(stream) => stream,
            Err(e) => {
                return if e.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(e.into())
                };
            }
        };

        stream.write_all(&Request::MonitorMode.to_packet()).await?;

        let mut packet = Packet::default();

        stream.read_exact(&mut packet).await.context("Socket closed")?;

        match Response::try_from(packet)? {
            Response::Done => *attempt = 1,
            response => return Err(anyhow!(response.to_string())),
        }

        let (set_sender, mut set_receiver) = channel::<Set>(100);

        sender.send(Message::Connected(set_sender)).await?;

        if let Err(e) = Self::io_loop(&mut stream, sender, &mut set_receiver).await {
            warn!("{e}");
        }

        sender.send(Message::Disconnected).await?;

        Ok(())
    }

    async fn io_loop(stream: &mut UnixStream, sender: &Sender<Message>, set_receiver: &mut Receiver<Set>) -> Result<()> {
        let mut packet = Packet::default();

        loop {
            tokio::select! {
                result = stream.read_exact(&mut packet) => {
                    result.context("Socket closed")?;

                    sender.send(Message::Set(Item::try_from(packet)?)).await?;
                }
                result = set_receiver.recv() => {
                    let Some(set) = result else {
                        break;
                    };

                    stream.write_all(&set.to_packet()).await?;
                }
            }
        }

        Ok(())
    }
}
