"""Synthetic evidence for the Talk matrix. Run with python3 -B ci/talk-live/test_report.py."""

from contextlib import redirect_stdout
from copy import deepcopy
from io import StringIO
import json
import sys
import unittest
from unittest.mock import patch

import plan
import report


T0 = 1_800_000_000
GROUP = "group-web-android-web2"
DROP = "voice-web-calls-android-drop"
RECEIPT = "receipt-android-web"
CLOSED = "closed-android-web"
MESSAGES = "messages-android-web"


def fixture(scene, delay=1_000):
    """Make observations from the public schedule only. All event times are milliseconds."""
    start = (T0 + scene["at"]) * 1000
    steps = scene["steps"]
    rows = {}
    notice = next((x["at"] for x in steps if x["do"] == "tapNotification"), None)
    closed = scene.get("after", False)
    for who in sorted({s["who"] for s in steps}):
        row = rows[who] = {"actor": who, "scenario": scene["id"], "plannedAt": start, "events": []}

        def emit(what, ms, **extra):
            row["events"].append({"what": what, "t": start + ms, **extra})

        emit("start", notice * 1000 + delay + 500 if closed and who == "android" else 0)
        for step in (s for s in steps if s["who"] == who and s["do"] != "close"):
            ms, action = step["at"] * 1000, step["do"]
            if action == "waitText" and step["at"] == notice:
                ms += delay + 3100  # The chat opened from the notification.
            if action == "tapNotification" and closed:
                ms += delay + 600  # A second instrumentation after the lane's observation.
            emit(action, ms)
            if action in ("call", "answer"):
                if action == "call":
                    emit("tapped", 500)
                else:
                    emit("ringing", 1000)
                    emit("answered", 2000)
                emit("live", 5000)
                row["joinMs"] = 3000
            elif action in ("expectEnded", "hangup", "endAll"):
                if action == "expectEnded":
                    row["endedSeenAt"] = start + ms + 500
                else:
                    emit("endPressed", ms)
                row["lastLiveAt"] = start + ms - 1000
                emit("closed", ms + 2000)
            elif action in ("waitText", "waitVoice"):
                emit("arrived", ms + (5000 if action == "waitVoice" else 500))
            elif action in ("send", "voice"):
                if who == "web" and action == "send":
                    emit("submit", ms + 50)
                emit("sent", ms + (4000 if action == "voice" else 200))
                if step.get("unread"):
                    emit("unread", ms + 250)
            elif action == "waitRead":
                emit("read", 9000 if scene["id"] == RECEIPT else ms + 200)
            elif action == "tapNotification":
                post = notice * 1000 + delay
                emit("notified", post + 1000, postedAt=start + post)
                emit("noticeTapped", post + 2000)
                emit("opened", post + 3000)
            elif action in ("edit", "transcribe"):
                emit("edited" if action == "edit" else "transcript", ms + 250)
            if step.get("preview"):
                emit("preview", ms + (100 if action == "send" else 600))
        row["events"].sort(key=lambda e: e["t"])

    if scene["id"] == GROUP:
        for i, row in enumerate(rows.values()):
            row["together"] = [start + t * 1000 + i * 100 for t in range(10, 80)]
    if scene["id"] == DROP:
        rows["android"]["reconnecting"] = {"times": 1, "ms": 23_000, "unfinished": False}
        rows["android"]["recovery"] = {k: start + ms for k, ms in {
            "beforeAudioAt": 13_000, "offAt": 25_000, "lostAt": 25_500, "reconnectingAt": 26_000,
            "onAt": 40_000, "validatedAt": 44_000, "resumedAt": 49_000, "audioAt": 55_000,
            "foregroundAt": 96_000, "foregroundLiveAt": 96_500, "foregroundAudioAt": 103_000,
        }.items()}
        rows["web"]["recovery"] = {"beforeAudioAt": start + 11_000, "audioAt": start + 53_000,
                                   "foregroundAudioAt": start + 101_000}
    if closed:
        send = start + notice * 1000
        rows["android-lane"] = {"actor": "android-lane", "scenario": scene["id"], "checkedAt": send - 3500,
                                "closedBeforeSend": True, "notifiedAt": send + delay}
    return rows


def event(row, name):
    return next(e for e in row["events"] if e["what"] == name)


class Matrix(unittest.TestCase):
    def setUp(self):
        self.plan = plan.plan("android-web", T0)
        self.scenes = {s["id"]: s for s in self.plan["scenarios"]}

    def problems(self, scene, rows):
        with redirect_stdout(StringIO()):
            return report.verify(scene, rows, (T0 + scene["at"]) * 1000)

    def cli(self, p, rows, strict=True):
        # Exercise the actual reader and exit status without touching a device or user data.
        files = {"plan": json.dumps(p), "rows": "".join("callq " + json.dumps(r) + "\n" for r in rows)}
        args = ["report.py", "plan", "rows"] + (["--verify-android-web"] if strict else [])
        with patch.object(sys, "argv", args), patch("builtins.open", lambda path, **kw: StringIO(files[path])), redirect_stdout(StringIO()):
            report.main()

    def test_schedule_and_apple_compatibility(self):
        self.assertEqual([(k, v["at"]) for k, v in self.scenes.items()], [
            ("voice-android-calls-web", 0), (DROP, 140), ("video-android-calls-web", 330), (MESSAGES, 485),
            (RECEIPT, 935), (GROUP, 1065), ("preview-android-web", 1215), (CLOSED, 1400)])
        self.assertEqual(self.plan["end"], 1570)
        self.assertEqual([x["do"] for x in self.scenes[RECEIPT]["steps"] if x["who"] == "android"], ["waitText"])
        verbs = set("call answer mute unmute cameraOn cameraOff flip netOff netOn background foreground hangup "
                    "endAll expectEnded send edit waitText sticker gif waitPicture waitVoice voice transcribe "
                    "waitRead close tapNotification".split())
        for mode, duration in (("iphone-web", 1440), ("apps", 635), ("all", 3215)):
            p = plan.plan(mode, 0)
            self.assertEqual(p["end"], duration)
            self.assertNotIn(RECEIPT, [s["id"] for s in p["scenarios"]])
            for s in p["scenarios"]:
                for st in s["steps"]:
                    if st["who"] == "iphone":
                        self.assertIn(st["do"], verbs)
                        self.assertFalse(s.get("after"))
            self.cli(p, [], strict=False)  # Existing Apple reporting stays available.

    def test_start_times_and_full_input(self):
        rows = [r for s in self.scenes.values() for r in fixture(s).values()]
        self.cli(self.plan, rows)
        negotiated = plan.plan("android-web", 0)
        start = {"actor": "web", "event": "start said", "t0": T0}
        self.cli(negotiated, [start, *rows])
        for p, broken in [(negotiated, rows), (negotiated, [start, start, *rows]),
                          (negotiated, [dict(start, t0=T0 + 1), *rows]), (self.plan, [start, *rows]),
                          (self.plan, rows[1:]), (self.plan, [rows[0], *rows])]:
            with self.assertRaises(SystemExit) as result:
                self.cli(p, broken)
            self.assertEqual(result.exception.code, 1)

    def test_fixture_contains_only_public_labels_and_numeric_measurements(self):
        for s in self.scenes.values():
            for actor, row in fixture(s).items():
                self.assertIn(actor, {"web", "web2", "android", "android-lane"})
                for e in row.get("events", []):
                    self.assertLessEqual(e.keys(), {"what", "t", "postedAt"})
                    self.assertRegex(e["what"], r"^[A-Za-z]+$")
                encoded = json.dumps(row)
                self.assertNotRegex(encoded, r"https?://|@|[Pp]assword|[Tt]oken|[Cc]ookie")
                for name in self.plan["names"].values():
                    self.assertNotIn(name, encoded)
                self.assertNotIn('"text"', encoded)

    def test_removing_each_observation_fails(self):
        missing = set()
        for scene in self.scenes.values():
            valid = fixture(scene)
            self.assertEqual(self.problems(scene, valid), [])
            for who, row in valid.items():
                self.assertTrue(self.problems(scene, {k: v for k, v in valid.items() if k != who}))
                for i, e in enumerate(row.get("events", [])):
                    changed = deepcopy(valid)
                    del changed[who]["events"][i]
                    if not self.problems(scene, changed):
                        missing.add(e["what"])
                for key in row.keys() - {"actor", "scenario", "events"}:
                    for part in row[key] if isinstance(row[key], dict) else [None]:
                        changed = deepcopy(valid)
                        if part:
                            del changed[who][key][part]
                        else:
                            del changed[who][key]
                        if not self.problems(scene, changed):
                            missing.add(part or key)
        self.assertEqual(missing, set())

    def test_invalid_steps_and_elapsed_times(self):
        scene = self.scenes[GROUP]
        for field in ("failed", "late"):
            rows = fixture(scene)
            rows["android"]["events"].append({"what": field, "t": rows["android"]["plannedAt"] + 85_000})
            self.assertTrue(self.problems(scene, rows))
        for key, offset in (("joinMs", -1), ("joinMs", 200_000), ("endedSeenAt", -2000), ("endedSeenAt", 3000),
                            ("lastLiveAt", -7500), ("closed", -1000), ("closed", 45_001), ("live", 1000), ("start", -1)):
            with self.subTest(key=key, offset=offset):
                rows = fixture(scene)
                a = rows["android"]
                pressed = event(rows["web"], "endPressed")["t"]
                if key in a:
                    a[key] = offset if key == "joinMs" else pressed + offset
                else:
                    event(a, key)["t"] = -1 if key == "start" else pressed + offset
                self.assertTrue(self.problems(scene, rows))

    def test_disjoint_or_sparse_group_observations(self):
        scene = self.scenes[GROUP]
        for gap in (False, True):
            rows = fixture(scene)
            for i, r in enumerate(rows.values()):
                t = r["plannedAt"] + 10_000
                r["together"] = [t + j * 5000 for j in range(6)] if gap else [t + i * 10_000 + j * 1000 for j in range(5)]
            self.assertTrue(self.problems(scene, rows))

    def test_unrecovered_or_impossible_drop(self):
        scene = self.scenes[DROP]
        for key, ms in (("onAt", 28_000), ("lostAt", 40_001), ("reconnectingAt", 0),
                        ("beforeAudioAt", 31_000), ("audioAt", 42_000), ("audioAt", 75_100),
                        ("validatedAt", 36_000), ("foregroundLiveAt", 94_000), ("foregroundAudioAt", 94_000)):
            with self.subTest(key=key):
                rows = fixture(scene)
                rows["android"]["recovery"][key] = rows["android"]["plannedAt"] + ms
                self.assertTrue(self.problems(scene, rows))
        for key, value in (("ms", -1), ("ms", 999_000), ("unfinished", True), ("times", 0)):
            with self.subTest(counter=key, value=value):
                rows = fixture(scene)
                rows["android"]["reconnecting"][key] = value
                self.assertTrue(self.problems(scene, rows))

    def test_receipt_requires_read_after_open_without_reply(self):
        scene = self.scenes[RECEIPT]
        for key in ("reply", "early", "reversed", "negative"):
            with self.subTest(case=key):
                rows = fixture(scene)
                web, phone = rows["web"], rows["android"]
                opening = event(phone, "waitText")["t"]
                if key == "reply":
                    phone["events"].append({"what": "sent", "t": opening + 700})
                elif key == "reversed":
                    event(web, "unread")["t"] = opening + 250
                    event(web, "read")["t"] = opening
                else:
                    event(web, "read")["t"] = -1 if key == "negative" else opening - 1500
                self.assertTrue(self.problems(scene, rows))

    def test_delivery_tap_and_opening_have_distinct_limits(self):
        for key in (MESSAGES, CLOSED):
            s = self.scenes[key]
            self.assertEqual(self.problems(s, fixture(s, 45_000)), [])
            self.assertEqual(self.problems(s, fixture(s, 60_000)), [])
            self.assertTrue(self.problems(s, fixture(s, 60_001)))
            self.assertTrue(self.problems(s, fixture(s, -2000)))
            for action, offset in (("notified", -1), ("noticeTapped", -1), ("noticeTapped", 30_001),
                                   ("opened", 0), ("opened", 32_001), ("arrived", 1500)):
                with self.subTest(scene=key, action=action, offset=offset):
                    rows = fixture(s)
                    phone = rows["android"]
                    post = event(phone, "notified")["postedAt"]
                    last = next(e for e in reversed(phone["events"]) if e["what"] == action)
                    last["t"] = post + offset
                    self.assertTrue(self.problems(s, rows))
            rows = fixture(s)
            del event(rows["android"], "notified")["postedAt"]
            self.assertTrue(self.problems(s, rows))

    def test_closed_app_requires_a_recent_preflight_and_fresh_post(self):
        s = self.scenes[CLOSED]
        for key, offset in (("checkedAt", -5001), ("checkedAt", 0), ("notifiedAt", -1000),
                            ("notifiedAt", 60_001), ("notifiedAt", 12_000), ("closedBeforeSend", False)):
            with self.subTest(key=key, offset=offset):
                rows = fixture(s)
                lane = rows["android-lane"]
                send = rows["android"]["plannedAt"] + 20_000
                lane[key] = False if key == "closedBeforeSend" else send + offset
                self.assertTrue(self.problems(s, rows))


if __name__ == "__main__":
    unittest.main()
