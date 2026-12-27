//! LED, battery, charger and lid access through /sys and /proc.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::light::{Charge, Led, Power};

const LED: &str = "sys/class/leds/chromeos:multicolor:power";
const SUPPLIES: &str = "sys/class/power_supply";
const LIDS: &str = "proc/acpi/button/lid";

fn read(path: impl AsRef<Path>) -> io::Result<String> {
    let path = path.as_ref();
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.trim().to_owned()),
        Err(e) => Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
    }
}

fn entries(dir: PathBuf) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
}

pub struct PowerLed {
    dir: PathBuf,
    channels: Vec<String>,
    dry_run: bool,
    /// None if a write failed and the real state is unknown.
    state: Option<Led>,
}

impl PowerLed {
    pub fn find(root: &Path, dry_run: bool) -> Result<Self, String> {
        let dir = root.join(LED);
        let channels = read(dir.join("multi_index")).map_err(|e| {
            format!("this laptop has no supported power button LED, or the leds_cros_ec driver is not loaded ({e})")
        })?;
        Ok(Self {
            dir,
            channels: channels.split_whitespace().map(str::to_owned).collect(),
            dry_run,
            state: Some(Led::Auto),
        })
    }

    /// Hands the LED to the firmware, whatever state it is in.
    pub fn restore(&mut self) -> io::Result<()> {
        self.state = None;
        self.set(Led::Auto)
    }

    pub fn set(&mut self, led: Led) -> io::Result<()> {
        if self.state == Some(led) {
            return Ok(());
        }
        let manual = matches!(self.state, Some(Led::Off | Led::On(_)));
        self.state = None;
        if led == Led::Auto {
            self.write("trigger", "chromeos-auto")?;
        } else {
            if !manual {
                self.write("trigger", "none")?;
            }
            if let Led::On(colour) = led {
                // The firmware shows one colour at a time.
                let values: Vec<_> = self
                    .channels
                    .iter()
                    .map(|c| if c == colour.name() { "100" } else { "0" })
                    .collect();
                self.write("multi_intensity", &values.join(" "))?;
                self.write("brightness", "100")?;
            } else {
                self.write("brightness", "0")?;
            }
        }
        self.state = Some(led);
        if self.dry_run {
            println!("led: {led:?}");
        }
        Ok(())
    }

    fn write(&self, name: &str, value: &str) -> io::Result<()> {
        if self.dry_run {
            Ok(())
        } else {
            fs::write(self.dir.join(name), value)
        }
    }
}

pub struct PowerSource {
    battery: PathBuf,
    mains: Vec<PathBuf>,
    lids: Vec<PathBuf>,
}

impl PowerSource {
    pub fn find(root: &Path) -> Result<Self, String> {
        let supplies = entries(root.join(SUPPLIES));
        let is = |path: &Path, kind: &str| read(path.join("type")).is_ok_and(|t| t == kind);
        // Wireless mice and keyboards also show up as batteries, with this scope.
        let peripheral = |path: &Path| read(path.join("scope")).is_ok_and(|s| s == "Device");
        Ok(Self {
            battery: supplies
                .iter()
                .find(|p| is(p, "Battery") && !peripheral(p))
                .ok_or("no laptop battery found")?
                .clone(),
            mains: supplies
                .iter()
                .filter(|p| is(p, "Mains"))
                .cloned()
                .collect(),
            lids: entries(root.join(LIDS)),
        })
    }

    pub fn read(&self) -> io::Result<Power> {
        let percent = read(self.battery.join("capacity"))?;
        let percent = percent.parse().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("bad battery capacity {percent:?}"),
            )
        })?;
        let charge = match read(self.battery.join("status"))?.as_str() {
            "Charging" => Charge::Charging,
            "Discharging" => Charge::Discharging,
            _ => Charge::Idle,
        };
        let plugged_in = if self.mains.is_empty() {
            charge != Charge::Discharging
        } else {
            self.mains
                .iter()
                .any(|p| read(p.join("online")).is_ok_and(|v| v == "1"))
        };
        let lid_closed = self
            .lids
            .iter()
            .any(|p| read(p.join("state")).is_ok_and(|s| s.contains("closed")));
        Ok(Power {
            percent,
            charge,
            plugged_in,
            lid_closed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Colour;

    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("glow-{}-{name}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn put(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("{text}\n")).unwrap();
        }
        fn led(&self, name: &str) -> String {
            read(self.0.join(LED).join(name)).unwrap()
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn finds_the_laptop_battery_among_peripherals() {
        let root = Root::new("power");
        assert!(PowerSource::find(&root.0).is_err());
        root.put("sys/class/power_supply/AAA_mouse/type", "Battery");
        root.put("sys/class/power_supply/AAA_mouse/scope", "Device");
        assert!(PowerSource::find(&root.0).is_err());
        root.put("sys/class/power_supply/BAT7/type", "Battery");
        root.put("sys/class/power_supply/BAT7/capacity", "42");
        root.put("sys/class/power_supply/BAT7/status", "Not charging");
        root.put("sys/class/power_supply/AC/type", "Mains");
        root.put("sys/class/power_supply/AC/online", "1");
        root.put("proc/acpi/button/lid/LID0/state", "state:      closed");
        let power = PowerSource::find(&root.0).unwrap().read().unwrap();
        assert_eq!((power.percent, power.charge), (42, Charge::Idle));
        assert!(power.plugged_in && power.lid_closed);

        root.put("sys/class/power_supply/BAT7/capacity", "lots");
        assert!(PowerSource::find(&root.0).unwrap().read().is_err());
    }

    #[test]
    fn writes_one_colour_and_restores() {
        let root = Root::new("led");
        assert!(PowerLed::find(&root.0, false).is_err());
        root.put(
            &format!("{LED}/multi_index"),
            "red green blue yellow white amber",
        );
        let mut led = PowerLed::find(&root.0, false).unwrap();
        led.set(Led::On(Colour::Yellow)).unwrap();
        assert_eq!(root.led("trigger"), "none");
        assert_eq!(root.led("multi_intensity"), "0 0 0 100 0 0");
        assert_eq!(root.led("brightness"), "100");
        led.set(Led::Off).unwrap();
        assert_eq!(root.led("brightness"), "0");
        led.set(Led::Auto).unwrap();
        assert_eq!(root.led("trigger"), "chromeos-auto");
        root.put(&format!("{LED}/trigger"), "none");
        led.restore().unwrap();
        assert_eq!(root.led("trigger"), "chromeos-auto");
    }
}
