#!/usr/bin/env python3
"""ci/talk-live/report.py PLAN FILE... [--verify-android-web] - live Talk figures.

Reads the plan (ci/talk-live/plan.py's JSON) and every client's "callq
{...}" lines from FILEs (the Android run's shots/callq-*.txt, the web's
golive log, the iPhone's callq-iphone.txt; any file holding such lines),
and prints one table per scenario:

  - each client's join time (from its call or answer to the call live),
    Reconnecting (times and seconds), its sound and pictures both ways
    where it measures them, the sources it showed and any failed step;
  - across clients: the ring's way (the caller's tap to the ring at the
    other end), the hang-up's way (one's hang-up or End for everyone to
    Call ended at the other end), the network's return (an app's network
    back to its Reconnecting gone).

Times are the clients' clocks (NTP on every machine); a few tens of
milliseconds either way are the clocks', not the call's.

Use --verify-android-web with the complete Android and browser logs,
including the lane's closed-app row, to require the cross-client checks.
Earlier runs and other plans can still be read without this option.
"""
from collections import Counter
import json
import re
import sys


def lines(paths):
    for p in paths:
        for raw in open(p, errors="replace"):
            m = re.search(r"callq (\{.*\})\s*$", raw)
            if m:
                try:
                    yield json.loads(m.group(1))
                except json.JSONDecodeError:
                    pass


def first(events, what):
    return next((e["t"] for e in events if e.get("what") == what), None)


def overlap(readings, start, end):
    """Longest common stretch observed by every participant, in ms."""
    common = [(start, end)]
    for stamps in readings:
        spans = []
        for t in sorted(set(stamps)):
            if not spans or t - spans[-1][1] > 2500:
                spans.append([t, t])
            else:
                spans[-1][1] = t
        common = [(max(a, c), min(b, d)) for a, b in common for c, d in spans if a < d and c < b]
    return max((b - a for a, b in common), default=0)


def verify(s, got, start):
    """Check independent observations against each other and the plan."""
    problems = []

    def need(ok, reason):
        if not ok:
            problems.append(reason)

    def event(who, what):
        return first(got[who].get("events", []), what) or 0

    steps = s["steps"]
    actors = {x["who"] for x in steps}
    if actors - got.keys():
        return ["missing actor " + who for who in sorted(actors - got.keys())]
    for who in sorted(actors):
        row = got[who]
        observed = row.get("events", [])
        events = Counter(e["what"] for e in observed)
        times = [e.get("t", 0) for e in observed]
        asked = Counter(x["do"] for x in steps if x["who"] == who and x["do"] != "close")
        need(row.get("plannedAt") == start and events["start"] == 1, who + " plan time or start")
        # A scenario may start sampling just before its scheduled time.
        # Observations on one device must still follow its own clock.
        need(times == sorted(times) and all(start - 500 <= t <= start + s["len"] * 1000 for t in times),
             who + " events outside the scenario or out of order")
        need(not (asked - events) and not events["failed"] and not events["late"], who + " missing or failed step")
        # The step is logged before the action. Its result has to follow.
        results = {
            "tapped": asked["call"], "ringing": asked["answer"], "answered": asked["answer"],
            "sent": asked["send"] + asked["voice"], "edited": asked["edit"],
            "arrived": asked["waitText"] + asked["waitVoice"], "transcript": asked["transcribe"],
            "read": asked["waitRead"],
        }
        if who == "web":
            results["submit"] = asked["send"]
        for what, count in results.items():
            need(events[what] == count, f"{who} expected {count} {what} events, got {events[what]}")
        if any(x.get("preview") and x["who"] == who for x in steps):
            need(events["preview"] == 1, who + " missing preview")

    hang = next((x for x in steps if x["do"] in ("hangup", "endAll")), None)
    if hang:
        pressed = event(hang["who"], "endPressed")
        scheduled = start + hang["at"] * 1000
        need(scheduled - 500 <= pressed <= scheduled + 30_000, "hang-up outside schedule")
        for who in sorted(actors):
            row = got[who]
            close = event(who, "closed")
            action = event(who, "answered") or event(who, "tapped")
            live = event(who, "live")
            need(start - 500 <= action <= live < pressed and 0 <= row.get("joinMs", -1) <= live - action + 500,
                 who + " missing live join or impossible duration")
            need(pressed - 3000 <= row.get("lastLiveAt", 0) <= close, who + " left before hang-up")
            need(pressed - 500 <= close <= pressed + 45_000, who + " did not close on hang-up")
            if who != hang["who"]:
                need(pressed - 500 <= row.get("endedSeenAt", 0) <= close, who + " missing or early Call ended")
        if hang["do"] == "endAll":
            together = overlap((got[w].get("together", []) for w in actors), start, pressed)
            print(f"  Observed three-way overlap {together} ms")
            need(actors == {"android", "web", "web2"} and together >= 2000, "no simultaneous three-way call")

    if any(x["do"] == "netOn" for x in steps):
        a = got["android"].get("recovery", {})
        off, on = a.get("offAt", 0), a.get("onAt", 0)
        net, live = a.get("validatedAt", 0), a.get("resumedAt", 0)
        background, foreground = event("android", "background"), event("android", "foreground")
        planned = {x["do"]: x["at"] * 1000 for x in steps}
        need(abs(on - off - (planned["netOn"] - planned["netOff"])) <= 1000, "wrong outage length")
        need(off <= a.get("lostAt", 0) < on and off <= a.get("reconnectingAt", 0) < on, "no measured interruption")
        need(on <= net < background and on <= live < background, "network or clock never recovered")
        need(foreground <= a.get("foregroundAt", 0) <= a.get("foregroundLiveAt", 0) < pressed, "no live foreground return")
        rec = got["android"].get("reconnecting", {})
        need(rec.get("times", 0) > 0 and 0 < rec.get("ms", 0) <= pressed - start and rec.get("unfinished") is False,
             "no completed reconnect interval")
        if on and net and live:
            print(f"  Network off {on - off} ms, restore to validated {net - on} ms, to live clock {live - on} ms")
        for who in ("android", "web"):
            r = got[who].get("recovery", {})
            audio, back = r.get("audioAt", 0), r.get("foregroundAudioAt", 0)
            need(start <= r.get("beforeAudioAt", 0) < off + 500, who + " missing audio before drop")
            need((max(net, live) if who == "android" else on - 500) <= audio < background, who + " missing recovered audio")
            need((a.get("foregroundLiveAt", 0) if who == "android" else foreground - 500) <= back < pressed,
                 who + " missing foreground audio")
            if audio and back:
                print(f"  {who} sustained incoming audio after restore {audio - on} ms, after foreground {back - foreground} ms")

    if any(x.get("unread") for x in steps):
        opening = event("android", "waitText")
        unread, read = event("web", "unread"), event("web", "read")
        need(start <= unread <= opening + 500 and max(unread, opening - 500) <= read and event("android", "arrived") >= opening,
             "no read transition when Android opened the message")
        need(not event("android", "sent"), "reply could have supplied the read")
        if read:
            print(f"  Read without reply {read - opening} ms after Android started opening the chat")

    notice = next((x for x in steps if x["do"] == "tapNotification"), None)
    if notice:
        planned = start + notice["at"] * 1000
        submitted = max((e["t"] for e in got["web"]["events"] if e["what"] == "submit"), default=0)
        posted = next((e.get("postedAt", 0) for e in got["android"]["events"] if e["what"] == "notified"), 0)
        observed = event("android", "notified")
        tapped, opened = event("android", "noticeTapped"), event("android", "opened")
        arrived = max((e["t"] for e in got["android"]["events"] if e["what"] == "arrived"), default=0)
        need(planned - 500 <= submitted <= posted + 500 and planned - 500 <= posted <= planned + 60_000,
             "stale, missing or late notification")
        seen = posted
        if s.get("after"):
            lane = got.get("android-lane", {})
            seen = lane.get("notifiedAt", 0)
            need(lane.get("closedBeforeSend") is True and planned - 5000 <= lane.get("checkedAt", 0) < planned,
                 "no pre-send proof that the app was closed")
            need(posted - 500 <= seen <= min(observed + 500, planned + 60_000), "missing or late lane observation")
        need(posted <= observed <= tapped <= seen + 30_000 and tapped <= opened <= tapped + 30_000,
             "notification observation, tap or opening late or out of order")
        need(opened <= arrived <= min(opened + 90_000, start + s["len"] * 1000), "missing or late content after tap")
        if posted and submitted and opened:
            print(f"  Send to post {posted - submitted} ms, post to tap {tapped - posted} ms,"
                  f" tap to open {opened - tapped} ms, open to message {arrived - opened} ms")
    return problems


def main():
    plan = json.load(open(sys.argv[1]))
    strict = sys.argv[-1] == "--verify-android-web"
    if strict and plan["mode"] != "android-web":
        sys.exit("Verification requires the android-web plan")
    issues, starts = [], []
    by = {}
    host_net = []
    for o in lines(sys.argv[2:-1] if strict else sys.argv[2:]):
        if o.get("actor") == "web" and o.get("event") == "start said":
            starts.append(o["t0"])
        if o.get("actor") == "iphone-host":
            host_net.append(o)
        if "scenario" in o:
            actors = by.setdefault(o["scenario"], {})
            if o["actor"] in actors:
                issues.append(f"{o['scenario']} duplicate {o['actor']}")
            actors[o["actor"]] = o
    t0 = plan["t0"] or (starts[0] if len(starts) == 1 else 0)
    if strict and (not t0 or (plan["t0"] and starts)):
        issues.append("missing or inconsistent start")
    for s in plan["scenarios"]:
        got = by.get(s["id"], {})
        print(f"\n== {s['id']}")
        if strict:
            issues.extend(f"{s['id']} {reason}" for reason in verify(s, got, (t0 + s["at"]) * 1000))
        if not got:
            print("  no client reported")
            continue
        for actor, o in sorted(got.items()):
            if actor == "android-lane":
                print(f"  Closed-app notification observed at {o.get('notifiedAt', 0)}")
                continue
            ev = o.get("events", [])
            if first(ev, "answeredByIntent"):
                print(f"  {actor} used the answer intent fallback. No Answer button tap was observed.")
            fails = [f"{e['step']}: {e['why'][:120]}" for e in ev if e.get("what") == "failed"]
            rec = o.get("reconnecting") or {}
            if "times" not in rec:
                rec = {"times": o.get("reconnectingTimes"), "ms": (o.get("reconnectingSeconds") or 0) * 1000}
            fig = o.get("figures") or {}
            media = []
            if fig:
                media.append(f"audio in/out {fig.get('audioInKbps')}/{fig.get('audioOutKbps')} kbit/s"
                             f" (slowest 10 s {fig.get('audioInMinKbps10s')}/{fig.get('audioOutMinKbps10s')})")
                media.append(f"video in/out {fig.get('videoInKbps')}/{fig.get('videoOutKbps')} kbit/s {fig.get('videoSizes')}")
                media.append(f"path {fig.get('paths')}")
            elif "audioKbps" in o:
                media.append(f"audio in {o['audioKbps']} kbit/s, video in {o['videoKbps']} kbit/s"
                             f" {o.get('width')}x{o.get('height')}@{o.get('fps')}, lost {o.get('audioLost')}/{o.get('videoLost')},"
                             f" concealed {o.get('concealedPct')}%, path {o.get('paths')}")
            print(f"  {actor}: join {o.get('joinMs')} ms, Reconnecting {rec.get('times')}x {round((rec.get('ms') or 0) / 1000, 1)} s"
                  + (f", shown {o.get('shown')}" if o.get("shown") else ""))
            for m in media:
                print(f"    {m}")
            for f in fails:
                print(f"    FAILED {f}")
        # Across clients.
        steps = s["steps"]
        caller = next((x["who"] for x in steps if x["do"] == "call"), None)
        if caller and caller in got:
            tapped = first(got[caller]["events"], "tapped")
            for x in steps:
                if x["do"] == "answer" and x["who"] in got:
                    rang = first(got[x["who"]]["events"], "ringing")
                    if tapped and rang:
                        print(f"  ring {caller} -> {x['who']}: {rang - tapped} ms")
        for x in steps:
            if x["do"] in ("hangup", "endAll") and x["who"] in got:
                t = first(got[x["who"]]["events"], x["do"])
                for y in steps:
                    if y["do"] == "expectEnded" and y["who"] in got:
                        seen = got[y["who"]].get("endedSeenAt")
                        if t and seen:
                            print(f"  {x['do']} {x['who']} -> Call ended at {y['who']}: {seen - t} ms")
                        elif t:
                            print(f"  {x['do']} {x['who']} -> {y['who']}: Call ended never seen")
            if x["do"] == "netOn" and x["who"] in got:
                o = got[x["who"]]
                t = first(o["events"], "netOn") or next((h["t"] for h in host_net if h.get("event") == "net-on"), None)
                print(f"  {x['who']} network back at +{round((t - first(o['events'], 'start')) / 1000) if t else '?'} s;"
                      f" Reconnecting {o.get('reconnecting', {}).get('times')}x")
    if strict and issues:
        for issue in issues:
            print("FAILED", issue)
        sys.exit(1)


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main()
