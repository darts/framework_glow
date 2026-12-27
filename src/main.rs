//! Shows battery level and fingerprint prompts on the Framework Laptop 13
//! power button LED.

mod bus;
mod config;
mod hardware;
mod light;

use std::{error::Error, path::PathBuf, process::ExitCode, time::Duration};

use tokio::{
    signal::unix::{SignalKind, signal},
    time::{MissedTickBehavior, interval, sleep_until},
};

use bus::{Bus, Event};
use config::Config;
use hardware::{PowerLed, PowerSource};
use light::Light;

const CONFIG: &str = "/etc/framework-glow.toml";
const POLL: Duration = Duration::from_secs(10);
/// EX_CONFIG. The systemd unit does not restart the service after this.
const BAD_CONFIG: u8 = 78;

const USAGE: &str = "\
Shows battery level and fingerprint prompts on the Framework power button LED.

Usage: framework-glow [OPTIONS]

  --config FILE  settings file (default: /etc/framework-glow.toml)
  --check        check the settings file and exit
  --dry-run      print LED changes instead of making them (no root needed)
  --restore      hand the LED back to the firmware and exit
  --version      print the version
  --help         print this help";

struct Args {
    config: PathBuf,
    check: bool,
    dry_run: bool,
    restore: bool,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut parsed = Args {
        config: CONFIG.into(),
        check: false,
        dry_run: false,
        restore: false,
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config") => {
                parsed.config = args.next().ok_or("--config needs a file")?.into();
            }
            Some("--check") => parsed.check = true,
            Some("--dry-run") => parsed.dry_run = true,
            Some("--restore") => parsed.restore = true,
            Some("--version") => {
                println!("framework-glow {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(None);
            }
            _ => return Err(format!("unknown option {}\n\n{USAGE}", arg.display())),
        }
    }
    Ok(Some(parsed))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if args.restore {
        return report(restore(args.dry_run));
    }
    let config = match Config::load(&args.config) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("Bad settings: {e}");
            return ExitCode::from(BAD_CONFIG);
        }
    };
    if args.check {
        println!("Settings are valid.");
        return ExitCode::SUCCESS;
    }
    report(start(config, args.dry_run))
}

fn report(result: Result<(), Box<dyn Error>>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn restore(dry_run: bool) -> Result<(), Box<dyn Error>> {
    Ok(PowerLed::find("/".as_ref(), dry_run)?.restore()?)
}

fn start(config: Config, dry_run: bool) -> Result<(), Box<dyn Error>> {
    let mut led = PowerLed::find("/".as_ref(), dry_run)?;
    let source = PowerSource::find("/".as_ref())?;
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(config, &mut led, &source));
    led.restore()?;
    result
}

async fn run(
    config: Config,
    led: &mut PowerLed,
    source: &PowerSource,
) -> Result<(), Box<dyn Error>> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut bus = Bus::connect().await?;
    let mut inhibitor = delay_sleep(&bus).await;
    let mut light = Light::new(config);
    let mut poll = interval(POLL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        let deadline = light.deadline();
        let mut read_power = false;
        let mut release = false;
        tokio::select! {
            _ = terminate.recv() => return Ok(()),
            _ = interrupt.recv() => return Ok(()),
            _ = poll.tick() => read_power = true,
            () = async { sleep_until(deadline.unwrap().into()).await }, if deadline.is_some() => {
                light.step();
            }
            event = bus.next() => match event? {
                Event::FingerNeeded(needed) => light.finger_needed(needed),
                Event::FingerprintResult { matched } => light.fingerprint_result(matched),
                Event::PowerChanged => read_power = true,
                Event::Sleep => {
                    light.sleep();
                    release = true;
                }
                Event::Wake => {
                    light.wake();
                    inhibitor = delay_sleep(&bus).await;
                    read_power = true;
                }
            },
        }
        if read_power {
            match source.read() {
                Ok(power) => light.power(power),
                Err(e) => eprintln!("Battery read failed: {e}"),
            }
        }
        // A failed write is retried on the next event or poll.
        if let Err(e) = led.set(light.led()) {
            eprintln!("LED write failed: {e}");
        }
        if release {
            drop(inhibitor.take()); // only now may the laptop sleep
        }
    }
}

async fn delay_sleep(bus: &Bus) -> Option<zbus::OwnedFd> {
    bus.delay_sleep()
        .await
        .inspect_err(|e| eprintln!("Cannot delay sleep: {e}"))
        .ok()
}
