#!/usr/bin/env python3
"""ci/talk-live/plan.py MODE T0 [--short] - the live Talk check's plan.

Hearth Talk's live check runs calls and messages between real clients on a
running Hearth: the Android app on an emulator (LiveTalkMatrix, the
Android lane's `live` step with HN_ONLY=talk-call), the iPhone app on a
simulator (TalkLiveTests, ci/apple/talk-live.sh on a GitHub macOS runner)
and the web in Chromium (Hearth's web/golive/talk-matrix.spec.ts, run from
the test machine). They run on different machines and start at different
times, so they meet on a clock: every client reads this plan, waits for
T0 (seconds since 1970, UTC; every machine keeps NTP time) and does its
own steps at the plan's times. With T0 0 each app says "callq ready <tag>"
to the web when it gets its machine. After every app is ready the web
chooses T0 two and a half minutes on and sends "callq start <tag> <T0>"
to each one. Nothing waits on another client except
through what the call or the chat shows (a ring, a message), so one
client failing a step costs that scenario alone.

The clients ("actors") and the temporary accounts' display names:
  android  Callq Ada     iphone  Callq Cy
  web      Callq Ben     web2    Callq Dee   (two pages of one browser)

MODE picks the scenarios:
  android-web  the Android app with the web (and web2 in the group call)
  iphone-web   the iPhone app with the web (and web2 in the group call)
  apps         the two apps together, then a group of android, iphone, web
  all          android-web, then iphone-web, then apps, in one sitting

Steps (the clients' own words, "do"):
  call {chat, video}   open the chat and press its voice or video call
  answer               wait for the ring and answer it
  hangup               the call's own end button (Leave on the web)
  endAll               End for everyone (a group call's host)
  expectEnded          wait for "Call ended" (and the call screen closing)
  mute, unmute         the microphone
  cameraOn, cameraOff  the camera
  flip                 the other camera (apps)
  share, unshare       share the screen (web)
  netOff, netOn        the device's network (Android: airplane mode;
                       iPhone: the runner's packet filter, done by
                       ci/apple/talk-live.sh; web: the page offline)
  background, foreground  the app to the background and back
  send {chat, text, reply?, preview?}  a message (reply: the text of the one
                       answered); waitText {chat, text, quote?, preview?}
                       its arrival; preview requires the draft and sent card
  edit {chat, text, to}  one's own message changed; waitText for `to`
  gif, sticker {chat}  the picker's first GIF or sticker; waitPicture
  voice {chat}         a voice note of about three seconds; waitVoice
  transcribe {chat}    Transcribe on the newest voice note: its words or
                       "No words heard" (emulators hear silence)
  waitRead {chat, text}  one's own message shown read
  tapNotification {chat}  (app, in the background or closed) the chat's
                       notification (its name, "New message"), tapped: the
                       chat opens
  close                (app) its process ended, as the system ends a
                       closed app (Android: the end of LiveTalkMatrix's
                       main run; scenarios marked "after" run then)
  openChat {chat}      just open it (a step before others in it)

A chat is named by the other actor ("web", "android"...) for a direct
chat, or "group" for the run's group chat (GROUPS, made by its `by` actor).

Each step's "at" is seconds after its scenario's start; a scenario starts
at T0 + its own "at". Calls are measured while they last by every client
in them; each client prints one "callq {...}" JSON line per scenario and
event (ci/talk-live/report.py joins them).
"""
import json
import os
import sys

# A short mark of this plan, in every message it sends.
TAG = os.urandom(3).hex()

NAMES = {"android": "Callq Ada", "iphone": "Callq Cy", "web": "Callq Ben", "web2": "Callq Dee"}
# The group chat of a run, one per mode (a later run of another mode must
# not find the last run's group, whose members differ).
GROUPS = {"android-web": "Callq Three A", "iphone-web": "Callq Three I", "apps": "Callq Three X", "all": "Callq Three X"}


def step(at, who, do, **kw):
    return {"at": at, "who": who, "do": do, **kw}


def pair_calls(app, peer, web):
    """Three calls of one app with a peer (the web, or the other app)."""
    s = []
    # 1. The app calls (voice); its microphone off for ten seconds; the
    # peer's camera on in the voice call for a while (a voice call that
    # turns into video); the caller hangs up.
    one = [
        step(0, app, "call", chat=peer, video=False),
        step(0, peer, "answer"),
        step(30, app, "mute"),
        step(40, app, "unmute"),
        step(75, app, "hangup"),
        step(75, peer, "expectEnded"),
    ]
    if web:
        one += [step(45, peer, "cameraOn"), step(60, peer, "cameraOff")]
    s.append({"id": f"voice-{app}-calls-{peer}", "len": 120, "steps": one})
    # 2. The peer calls (voice) and the app answers; the app's network
    # goes for 15 s and comes back; the app goes to the background for
    # 20 s; the caller (the peer) hangs up.
    s.append({"id": f"voice-{peer}-calls-{app}-drop", "len": 170, "steps": [
        step(0, peer, "call", chat=app, video=False),
        step(0, app, "answer"),
        step(25, app, "netOff"),
        step(40, app, "netOn"),
        step(75, app, "background"),
        step(95, app, "foreground"),
        step(125, peer, "hangup"),
        step(125, app, "expectEnded"),
    ]})
    # 3. Video, the app calls: the app's other camera; the web shares its
    # screen; the one answering hangs up.
    three = [
        step(0, app, "call", chat=peer, video=True),
        step(0, peer, "answer"),
        step(25, app, "flip"),
        step(90, peer, "hangup"),
        step(90, app, "expectEnded"),
    ]
    if web:
        three += [step(35, peer, "share"), step(65, peer, "unshare")]
    s.append({"id": f"video-{app}-calls-{peer}", "len": 135, "steps": three})
    return s


def group_call(host, others):
    """A video call of three in the group: the host starts it, the others
    answer its ring, the host ends it for everyone."""
    steps = [step(0, host, "call", chat="group", video=True)]
    for o in others:
        steps += [step(0, o, "answer"), step(80, o, "expectEnded")]
    steps.append(step(80, host, "endAll"))
    return {"id": f"group-{host}-" + "-".join(others), "len": 130, "steps": steps}


def messages(app, web):
    """Messages between an app and the web in their Encrypted chat."""
    a, w = app, web
    # Each plan's words its own (a chat keeps an earlier run's messages).
    t = TAG
    q1, q2, q2e = f"q1 hello from the web {t}", f"q2 reply from the phone {t}", f"q2 reply from the phone {t}, edited"
    q3, q4, q9 = f"q3 {t} a link https://en.wikipedia.org/wiki/Lagos", f"q4 hello from the phone {t}", f"q9 while away {t}"
    return {"id": f"messages-{a}-{w}", "len": 430, "steps": [
        step(0, w, "send", chat=a, text=q1),
        step(0, a, "waitText", chat=w, text=q1),
        step(10, a, "send", chat=w, text=q2, reply=q1),
        step(10, w, "waitText", chat=a, text=q2, quote="q1 hello"),
        step(25, a, "edit", chat=w, text=q2, to=q2e),
        step(25, w, "waitText", chat=a, text=q2e),
        step(35, w, "send", chat=a, text=q3),
        step(35, a, "waitText", chat=w, text=f"q3 {t} a link"),
        # No GIF or sticker here: the live Hearth has no GIPHY key and no
        # sticker packs (the picker shows nothing to send); the apps' UI
        # tests send them through the stand-in.
        step(80, a, "voice", chat=w),
        step(80, w, "waitVoice", chat=a),
        step(100, w, "voice", chat=a),
        step(100, a, "waitVoice", chat=w),
        step(115, a, "transcribe", chat=w),
        step(130, a, "send", chat=w, text=q4),
        step(130, w, "waitText", chat=a, text=q4),
        step(140, a, "waitRead", chat=w, text=q4),
        step(140, w, "waitRead", chat=a, text=q1),
        # A failed web receipt can wait 90 seconds. Still send the
        # notification probe, rather than timing out before it is sent.
        # In the background: the chat's notification (who wrote, never the
        # words), its tap opens the chat with the message.
        step(240, a, "background"),
        step(255, w, "send", chat=a, text=q9),
        step(255, a, "tapNotification", chat=w),
        step(255, a, "waitText", chat=w, text=q9),
    ]}


def receipt():
    # A reply itself advances the sender's read point on Hearth. Leave
    # Android on the list while the new message is sent, then open it.
    # No Android send in this scenario can stand in for the receipt.
    text = f"q5 visible without replying {TAG}"
    return {"id": "receipt-android-web", "len": 110, "steps": [
        step(0, "web", "send", chat="android", text=text, unread=True),
        step(1, "web", "waitRead", chat="android", text=text),
        step(8, "android", "waitText", chat="web", text=text),
    ]}


def preview(app, web):
    # Only the native sender fetches a preview. The web renders the
    # encrypted card; it must not fetch a recipient's links itself.
    text = f"preview {TAG} https://en.wikipedia.org/wiki/Lagos"
    return {"id": f"preview-{app}-{web}", "len": 165, "steps": [
        step(0, app, "send", chat=web, text=text, preview=True),
        step(0, web, "waitText", chat=app, text=text, preview=True),
    ]}


def closed(app, web):
    """The app closed (its process gone, as the system ends it): the
    chat's notification still comes, and its tap starts the app on the
    chat. Android: after LiveTalkMatrix's main run, whose end takes the
    app's process with it; the lane checks the notification came while
    closed, then LiveTalkMatrix#fromNotification taps it. iPhone: the UI
    test ends the app itself."""
    q10 = f"q10 while closed {TAG}"
    return {"id": f"closed-{app}-{web}", "len": 150, "after": app == "android", "steps": [
        step(0, app, "close"),
        step(20, web, "send", chat=app, text=q10),
        step(20, app, "tapNotification", chat=web),
        step(20, app, "waitText", chat=web, text=q10),
    ]}


def plan(mode, t0):
    chats, scenarios, closing = [], [], []
    actors = set()

    def with_web(app):
        actors.update({app, "web", "web2"})
        chats.append({"by": app, "with": ["web"]})
        scenarios.extend(pair_calls(app, "web", web=True))
        scenarios.append(messages(app, "web"))
        closing.append(closed(app, "web"))

    if mode in ("android-web", "all"):
        with_web("android")
    if mode == "android-web":
        scenarios.append(receipt())
    if mode in ("iphone-web", "all"):
        with_web("iphone")
    if mode in ("android-web", "iphone-web"):
        app = "android" if mode == "android-web" else "iphone"
        chats.append({"by": "web", "with": [app, "web2"], "name": GROUPS[mode]})
        scenarios.append(group_call("web", [app, "web2"]))
    if mode in ("apps", "all"):
        actors.update({"android", "iphone", "web"})
        chats.append({"by": "android", "with": ["iphone"]})
        chats.append({"by": "web", "with": ["android", "iphone"], "name": GROUPS[mode]})
        scenarios.extend(pair_calls("android", "iphone", web=False))
        scenarios.append(group_call("web", ["android", "iphone"]))
    if not scenarios:
        sys.exit(f"unknown mode {mode}")
    for app in ("android", "iphone"):
        if app in actors and mode != "apps":
            scenarios.append(preview(app, "web"))
    # The app closed last: on Android it is closed by the end of its test.
    scenarios.extend(closing)
    # One scenario after another, 20 s apart (a call's last screens close,
    # the ring of the next is not taken for the last's).
    at = 0
    for s in scenarios:
        s["at"] = at
        at += s["len"] + 20
    return {"t0": t0, "tag": TAG, "mode": mode, "names": {k: v for k, v in NAMES.items() if k in actors},
            "group": GROUPS[mode], "chats": chats, "scenarios": scenarios, "end": at}


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    print(json.dumps(plan(sys.argv[1], int(sys.argv[2])), separators=(",", ":")))
