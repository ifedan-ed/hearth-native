#!/usr/bin/env python3
"""ci/talk-live/report.py PLAN FILE... - the live Talk check's figures.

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
"""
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


def main():
    plan = json.load(open(sys.argv[1]))
    by = {}
    host_net = []
    for o in lines(sys.argv[2:]):
        if o.get("actor") == "iphone-host":
            host_net.append(o)
        if "scenario" in o:
            by.setdefault(o["scenario"], {})[o["actor"]] = o
    for s in plan["scenarios"]:
        got = by.get(s["id"], {})
        print(f"\n== {s['id']}")
        if not got:
            print("  no client reported")
            continue
        for actor, o in sorted(got.items()):
            ev = o.get("events", [])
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


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main()
