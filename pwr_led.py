#!/usr/bin/python3
"""Show battery level and fingerprint prompts on the Framework 13 power button LED.

Run as root, or with --dry-run to print LED changes instead of making them.
"""
import argparse
import glob
import os
import signal
import sys
import time

import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

LED = "/sys/class/leds/chromeos:multicolor:power"
BATTERY = "/sys/class/power_supply/BAT1"
MAINS = "/sys/class/power_supply/ACAD"
LID_GLOB = "/proc/acpi/button/lid/*/state"
POLL_SECONDS = 10

# Lowest percentage for each colour, in ascending order.
LEVELS = [(0, "red"), (20, "yellow"), (50, "green"), (90, "white")]

# Animations are (colour or None for off, milliseconds). BASE is the battery colour.
BASE = "base"
WINK = [("white", 800), (None, 100), ("white", 120), (None, 100)]
MATCH = [("green", 800), ("white", 300)]
NO_MATCH = [("red", 110), (None, 110)] * 3 + [("white", 300)]
SETTLE = [("white", 300)]
PLUGGED_IN = [(BASE, 250), (None, 150), (BASE, 1500), (None, 150)]
LOW_BATTERY = [("red", 300), (None, 200)] * 3


def read(path):
    with open(path) as f:
        return f.read().strip()


def next_level(current, percent, status):
    """Index into LEVELS. Colours only move in the direction the battery is
    heading, so a reading that wobbles around a threshold cannot flicker."""
    new = max(i for i, (low, _) in enumerate(LEVELS) if percent >= low)
    if current is None:
        return new
    if status == "Charging":
        return max(current, new)
    if status == "Discharging":
        return min(current, new)
    return new


def verify_animation(result, done):
    """Animation for an fprintd VerifyStatus signal, or None to keep going."""
    if not done:
        return None
    # Timeouts, cancelled prompts and reader errors all count as no match.
    return MATCH if result == "verify-match" else NO_MATCH


class Led:
    def __init__(self, dry_run):
        self.dry_run = dry_run
        self.channels = read(f"{LED}/multi_index").split()
        self.state = "auto"

    def _write(self, name, value):
        if not self.dry_run:
            with open(f"{LED}/{name}", "w") as f:
                f.write(value)

    def set(self, state):
        """state is a colour, None for off, or "auto" for firmware control."""
        if state == self.state:
            return
        try:
            if state == "auto":
                self._write("trigger", "chromeos-auto")
            else:
                if self.state == "auto":
                    self._write("trigger", "none")
                if state is None:
                    self._write("brightness", "0")
                else:
                    # The firmware shows one colour at a time.
                    self._write("multi_intensity", " ".join(
                        "100" if c == state else "0" for c in self.channels))
                    self._write("brightness", "100")
        except OSError as e:
            print(f"LED write failed: {e}", file=sys.stderr, flush=True)
            self.state = "auto"  # start over from the trigger next time
            return
        self.state = state
        if self.dry_run:
            print(f"{time.monotonic():.2f} led={state or 'off'}", flush=True)


class Service:
    def __init__(self, led, bus):
        self.led = led
        self.bus = bus
        self.level = None
        self.online = None
        self.sleeping = False
        self.lid_closed = False
        self.winking = False
        self.showing_result = False
        self.frames = []
        self.loop_frames = None
        self.timer = 0
        self.inhibit_fd = None

        def subscribe(sender, interface, member, path, callback):
            bus.signal_subscribe(sender, interface, member, path, None,
                                 Gio.DBusSignalFlags.NONE, callback)

        props = "org.freedesktop.DBus.Properties"
        fprint = "net.reactivated.Fprint"
        subscribe(fprint, props, "PropertiesChanged", None, self.on_finger)
        subscribe(fprint, f"{fprint}.Device", "VerifyStatus", None, self.on_verify)
        subscribe("org.freedesktop.UPower", props, "PropertiesChanged", None,
                  lambda *_: self.refresh())
        subscribe("org.freedesktop.login1", "org.freedesktop.login1.Manager",
                  "PrepareForSleep", "/org/freedesktop/login1", self.on_sleep)
        # Stop winking if fprintd dies in the middle of a prompt.
        Gio.bus_watch_name_on_connection(bus, fprint, Gio.BusNameWatcherFlags.NONE,
                                         None, lambda *_: self.stop_wink())
        self.inhibit_sleep()
        self.refresh()
        GLib.timeout_add_seconds(POLL_SECONDS, self.refresh)

    # --- drawing ---

    def base(self):
        return LEVELS[self.level][1] if self.level is not None else "auto"

    def hands_off(self):
        return self.sleeping or self.lid_closed

    def draw_base(self):
        if self.hands_off():
            self.led.set("auto")
        elif not self.timer:
            self.led.set(self.base())

    def cancel(self):
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = 0
        self.frames = []
        self.loop_frames = None
        self.showing_result = False

    def play(self, frames, loop=False):
        self.cancel()
        if self.hands_off():
            self.led.set("auto")
            return
        self.frames = list(frames)
        self.loop_frames = frames if loop else None
        self.step()

    def step(self):
        self.timer = 0
        if not self.frames and self.loop_frames:
            self.frames = list(self.loop_frames)
        if self.frames:
            colour, ms = self.frames.pop(0)
            self.led.set(self.base() if colour == BASE else colour)
            self.timer = GLib.timeout_add(ms, self.step)
        elif self.winking:  # a new prompt arrived while showing a result
            self.play(WINK, loop=True)
        else:
            self.showing_result = False
            self.draw_base()
        return GLib.SOURCE_REMOVE

    # --- battery, charger and lid ---

    def refresh(self):
        try:
            percent = int(read(f"{BATTERY}/capacity"))
            status = read(f"{BATTERY}/status")
            online = read(f"{MAINS}/online") == "1"
            lid_closed = any("closed" in read(p) for p in glob.glob(LID_GLOB))
        except (OSError, ValueError) as e:
            print(f"Battery read failed: {e}", file=sys.stderr, flush=True)
            return GLib.SOURCE_CONTINUE

        old_level, old_online, old_lid = self.level, self.online, self.lid_closed
        self.level = next_level(old_level, percent, status)
        self.online, self.lid_closed = online, lid_closed

        if lid_closed != old_lid:
            self.play(WINK if self.winking else [], loop=self.winking)
        if self.winking or self.showing_result:
            pass  # fingerprint feedback outranks everything below
        elif old_online is False and online:
            self.play(PLUGGED_IN)
        elif old_level and self.level == 0:
            self.play(LOW_BATTERY)
        else:
            self.draw_base()
        return GLib.SOURCE_CONTINUE

    # --- fingerprint ---

    def on_finger(self, _bus, _sender, _path, _iface, _signal, params):
        changed = params.unpack()[1]
        if changed.get("finger-needed") and not self.winking:
            self.winking = True
            if not self.showing_result:
                self.play(WINK, loop=True)
        elif changed.get("finger-needed") is False:
            self.stop_wink()

    def stop_wink(self):
        if self.winking:
            self.winking = False
            if not self.showing_result:
                self.play(SETTLE)  # replaced at once if a result follows

    def on_verify(self, _bus, _sender, _path, _iface, _signal, params):
        result, done = params.unpack()
        print(f"fingerprint: {result} done={done}", flush=True)
        frames = verify_animation(result, done)
        if frames:
            self.winking = False
            self.play(frames)
            self.showing_result = bool(self.timer)

    # --- sleep ---

    def inhibit_sleep(self):
        """Ask logind to wait for us, so the LED is handed back before sleep."""
        try:
            reply, fds = self.bus.call_with_unix_fd_list_sync(
                "org.freedesktop.login1", "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager", "Inhibit",
                GLib.Variant("(ssss)", ("sleep", "pwr-led",
                                        "Hand LED back to firmware", "delay")),
                GLib.VariantType("(h)"), Gio.DBusCallFlags.NONE, -1, None, None)
            self.inhibit_fd = fds.get(reply.unpack()[0])
        except GLib.Error as e:
            print(f"No sleep inhibitor: {e.message}", file=sys.stderr, flush=True)

    def on_sleep(self, _bus, _sender, _path, _iface, _signal, params):
        self.sleeping = params.unpack()[0]
        if self.sleeping:
            self.winking = False
            self.cancel()
            self.led.set("auto")
            if self.inhibit_fd is not None:
                os.close(self.inhibit_fd)
                self.inhibit_fd = None
        else:
            # The battery may have moved either way while asleep.
            self.level = self.online = None
            self.inhibit_sleep()
            self.refresh()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true",
                        help="print LED changes instead of making them")
    args = parser.parse_args()
    if not args.dry_run and os.geteuid() != 0:
        sys.exit("Needs root (or use --dry-run)")

    led = Led(args.dry_run)
    loop = GLib.MainLoop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        GLib.unix_signal_add(GLib.PRIORITY_HIGH, sig, loop.quit)
    try:
        service = Service(led, Gio.bus_get_sync(Gio.BusType.SYSTEM, None))
        loop.run()
        service.cancel()
    finally:
        led.set("auto")


if __name__ == "__main__":
    main()
