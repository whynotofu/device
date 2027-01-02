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
    sync::mpsc::{self, Receiver, Sender},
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
    set_queue: Option<Sender<Set>>,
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
        if let Some(set_queue) = &self.set_queue {
            if let Err(e) = set_queue.try_send(set) {
                warn!("set_request: {}", e);
            }
        } else {
            warn!("set_request: not connected");
        }
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::Connected(set_queue) => self.set_queue = Some(set_queue),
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

    const INTERVALS: [u16; 12] = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1200];

    pub fn run() -> ReceiverStream<Message> {
        let (queue, queue_reader) = mpsc::channel::<Message>(100);

        tokio::spawn(async move {
            let mut attempt = 1;

            loop {
                if let Err(e) = Self::connect(&queue, &mut attempt).await {
                    warn!("{e}");
                }

                if attempt <= Self::INTERVALS.len() {
                    tokio::time::sleep(Duration::from_secs(Self::INTERVALS[attempt - 1] as u64)).await;
                    attempt += 1;
                } else {
                    break;
                }
            }
        });

        ReceiverStream::new(queue_reader)
    }

    async fn connect(queue: &Sender<Message>, attempt: &mut usize) -> Result<()> {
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

        stream.write_all(&Request::MonitorMode.to_packet()).await.context("Socket closed")?;

        let mut packet = Packet::default();

        stream.read_exact(&mut packet).await.context("Socket closed")?;

        match Response::try_from(packet)? {
            Response::Done => *attempt = 1,
            response => return Err(anyhow!(response.to_string())),
        }

        let (set_queue, mut set_queue_reader) = mpsc::channel::<Set>(100);

        queue.send(Message::Connected(set_queue)).await?;

        if let Err(e) = Self::io_loop(&mut stream, queue, &mut set_queue_reader).await {
            warn!("{e}");
        }

        queue.send(Message::Disconnected).await?;

        Ok(())
    }

    async fn io_loop(stream: &mut UnixStream, queue: &Sender<Message>, set_queue_reader: &mut Receiver<Set>) -> Result<()> {
        let mut packet = Packet::default();

        loop {
            tokio::select! {
                result = stream.read_exact(&mut packet) => {
                    result.context("Socket closed")?;

                    queue.send(Message::Set(Item::try_from(packet)?)).await?;
                }
                result = set_queue_reader.recv() => {
                    if let Some(set) = result {
                        stream.write_all(&set.to_packet()).await?;
                    } else {
                        break;
                    }
                }
            }
        }

        Ok(())
    }
}
