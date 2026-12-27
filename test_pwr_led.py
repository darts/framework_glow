import unittest
from unittest import mock

import pwr_led as p


def colour(current, percent, status):
    names = [c for _, c in p.LEVELS]
    start = None if current is None else names.index(current)
    return names[p.next_level(start, percent, status)]


class Levels(unittest.TestCase):
    def test_thresholds(self):
        for percent, want in [(0, "red"), (19, "red"), (20, "yellow"), (49, "yellow"),
                              (50, "green"), (89, "green"), (90, "white"), (100, "white")]:
            self.assertEqual(colour(None, percent, "Discharging"), want, percent)

    def test_no_flicker(self):
        self.assertEqual(colour("green", 90, "Discharging"), "green")
        self.assertEqual(colour("white", 89, "Charging"), "white")

    def test_moves_with_the_battery(self):
        self.assertEqual(colour("white", 89, "Discharging"), "green")
        self.assertEqual(colour("green", 90, "Charging"), "white")
        self.assertEqual(colour("white", 89, "Not charging"), "green")


class Verify(unittest.TestCase):
    def test_results(self):
        self.assertIs(p.verify_animation("verify-match", True), p.MATCH)
        self.assertIs(p.verify_animation("verify-no-match", True), p.NO_MATCH)
        self.assertIs(p.verify_animation("verify-disconnected", True), p.NO_MATCH)
        self.assertIsNone(p.verify_animation("verify-retry-scan", False))


class Events(unittest.TestCase):
    """Battery events against a real Service, with D-Bus and sysfs faked."""

    def setUp(self):
        self.values = {"capacity": "60", "status": "Discharging", "online": "0",
                       "state": "state: open"}
        for patch in (mock.patch.object(p, "read", lambda f: self.values[f.split("/")[-1]]),
                      mock.patch.object(p.glob, "glob", lambda _: ["/lid/state"]),
                      mock.patch.object(p, "GLib"), mock.patch.object(p, "Gio"),
                      mock.patch.object(p.Service, "inhibit_sleep")):
            patch.start()
            self.addCleanup(patch.stop)
        p.GLib.timeout_add.return_value = 1
        self.led = mock.Mock()
        self.service = p.Service(self.led, mock.Mock())
        self.played = []
        real = self.service.play
        self.service.play = lambda f, loop=False: (self.played.append(f), real(f, loop))

    def update(self, **values):
        self.values.update(values)
        self.service.refresh()

    def finger(self, **changed):
        params = mock.Mock()
        params.unpack.return_value = ("", {k.replace("_", "-"): v for k, v in changed.items()}, [])
        self.service.on_finger(None, None, None, None, None, params)

    def sleep(self, going):
        params = mock.Mock()
        params.unpack.return_value = (going,)
        self.service.on_sleep(None, None, None, None, None, params)

    def test_start_is_quiet(self):
        self.led.set.assert_called_once_with("green")

    def test_plug_in_and_low(self):
        self.update(online="1", status="Charging")
        self.assertEqual(self.played, [p.PLUGGED_IN])
        self.update(online="0", status="Discharging", capacity="19")
        self.assertEqual(self.played[-1], p.LOW_BATTERY)

    def test_prompt_outranks_battery(self):
        self.finger(finger_needed=True)
        self.update(online="1", status="Charging")
        self.assertEqual(self.played, [p.WINK])

    def test_result_finishes_before_next_wink(self):
        self.finger(finger_needed=True)
        self.finger(finger_needed=False)
        params = mock.Mock()
        params.unpack.return_value = ("verify-no-match", True)
        self.service.on_verify(None, None, None, None, None, params)
        self.finger(finger_needed=True)
        self.assertEqual(self.played, [p.WINK, p.SETTLE, p.NO_MATCH])
        while self.played[-1] is p.NO_MATCH:
            self.service.step()
        self.assertEqual(self.played[-1], p.WINK)
        self.finger(finger_needed=False)
        self.assertEqual(self.played[-1], p.SETTLE)

    def test_lid_closed_hands_back(self):
        self.update(state="state: closed")
        self.led.set.assert_called_with("auto")
        self.finger(finger_needed=True)
        self.led.set.assert_called_with("auto")

    def test_sleep_hands_back_and_wake_rereads(self):
        self.sleep(True)
        self.led.set.assert_called_with("auto")
        self.values["capacity"] = "95"  # charged asleep, then unplugged
        self.sleep(False)
        self.led.set.assert_called_with("white")


if __name__ == "__main__":
    unittest.main()
