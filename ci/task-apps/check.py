#!/usr/bin/env python3
"""Hearth's tasks in other Android apps, checked with the real apps.

    ci/task-apps/check.py HEARTH_DIR APKS_DIR OUT_DIR

On the emulator adb sees (Android 13, a Google APIs image: adb root), with
the throwaway Hearth of ci/task-apps/hearth.sh in HEARTH_DIR and the apps'
APKs from F-Droid in APKS_DIR, for each way in turn:

- tasksorg: Tasks.org signed in to Hearth by its own CalDAV;
- davx5-tasksorg: DAVx5, its tasks in Tasks.org;
- davx5-jtx: DAVx5, its tasks in jtx Board.

Hearth starts with a list holding a repeating task with a time, priority,
tag and section, a parent with a subtask and a task due on a day. Each app
syncs them down (read from the app's own database), then a task is made, a
repeating one completed and the changes sync up (read from Hearth). What
was found goes to OUT_DIR/results.txt with the pictures, screens and
databases beside it: this reports, a person judges.
"""
import base64
import datetime
import http.cookiejar
import json
import pathlib
import re
import ssl
import subprocess
import sys
import time
import traceback
import urllib.request

HEARTH, APKS, OUT = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
URL = "https://10.0.2.2.sslip.io:8443"
USER, PASSWORD = "ada", "task-apps-check-9"
TLS = ssl.create_default_context(cafile=str(HEARTH / "ca.pem"))
OUT.mkdir(parents=True, exist_ok=True)
LOG = (OUT / "results.txt").open("a")


def say(*words):
    line = " ".join(str(w) for w in words)
    print(line, flush=True)
    LOG.write(line + "\n")
    LOG.flush()


# --- Hearth ---------------------------------------------------------------

jar = http.cookiejar.CookieJar()
opener = urllib.request.build_opener(urllib.request.HTTPSHandler(context=TLS), urllib.request.HTTPCookieProcessor(jar))
csrf = ""


def api(method, path, body=None):
    """A call as the web makes it: the session's cookie and its token."""
    global csrf
    req = urllib.request.Request(f"{URL}/api/v1{path}", method=method, data=None if body is None else json.dumps(body).encode())
    req.add_header("Content-Type", "application/json")
    req.add_header("Origin", URL)
    if csrf:
        req.add_header("X-CSRF-Token", csrf)
    try:
        with opener.open(req, timeout=30) as r:
            raw = r.read()
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"{method} {path}: {e.code} {e.read()[:300]}") from None
    got = json.loads(raw) if raw else {}
    csrf = got.get("csrf") or csrf
    return got


def tasks(name=None):
    got = api("GET", "/tasks")["tasks"] or []
    return got if name is None else next((t for t in got if t["summary"] == name), None)


def seed(name):
    """A list of its own for each way, with what the check looks at."""
    lst = api("POST", "/pim/collections", {"kind": "calendar", "name": name, "color": "#107c41", "components": ["VTODO"]})["id"]
    day = datetime.date.today() + datetime.timedelta(days=1)
    make = lambda **t: api("POST", "/tasks", {"list": lst, "task": t})
    api("PUT", f"/tasks/lists/{lst}/sections", {"sections": ["Bills"], "renamed": []})
    make(summary="Pay rent", due=f"{day}T09:00:00Z", zone="Europe/Berlin", priority=1, categories=["home"], rrule="FREQ=WEEKLY", section="Bills", description="To the landlord")
    trip = make(summary="Plan trip", priority=5)
    make(summary="Book hotel", parent=trip["uid"])
    make(summary="Buy milk", due=str(day), priority=9)
    return lst


# --- The phone ------------------------------------------------------------

way = "setup"
shots = 0


def adb(*args, check=False, text=True):
    r = subprocess.run(["adb", *args], capture_output=True, text=text, timeout=180)
    if check and r.returncode:
        raise RuntimeError(f"adb {' '.join(args)}: {r.stdout}{r.stderr}")
    return r.stdout


def sh(cmd):
    return adb("shell", cmd)


def dump(name=None):
    """The screen's nodes, as (text, description, class, x1, y1, x2, y2)."""
    for _ in range(4):
        xml = adb("exec-out", "uiautomator", "dump", "/dev/tty")
        if "<hierarchy" in xml:
            break
        time.sleep(1)
    if name:
        (OUT / f"{way}-{name}.xml").write_text(xml)
    nodes = []
    for m in re.finditer(r"<node [^>]*>", xml):
        at = dict(re.findall(r'([\w-]+)="([^"]*)"', m.group()))
        b = [int(n) for n in re.findall(r"\d+", at.get("bounds", ""))]
        if len(b) == 4:
            nodes.append((at.get("text", ""), at.get("content-desc", ""), at.get("class", ""), *b, at.get("checkable") == "true"))
    return nodes


def shot(name):
    global shots
    shots += 1
    (OUT / f"{way}-{shots:02}-{name}.png").write_bytes(adb("exec-out", "screencap", "-p", text=False))
    dump(f"{shots:02}-{name}")


def find(words, part=False):
    for n in dump():
        for v in n[:2]:
            v = v.replace("&amp;", "&").replace("&#10;", " ").strip()
            if v and (v.lower() == words.lower() or (part and words.lower() in v.lower())):
                return n
    return None


def tap_at(x, y):
    sh(f"input tap {int(x)} {int(y)}")
    time.sleep(1.2)


def tap(*choices, wait=12, part=False, scroll=True):
    """Taps the first of [choices] to be on screen; False when none came."""
    end = time.time() + wait
    while time.time() < end:
        for c in choices:
            n = find(c, part)
            if n:
                tap_at((n[3] + n[5]) / 2, (n[4] + n[6]) / 2)
                return True
        if scroll and time.time() > end - wait / 2:
            sh("input swipe 540 1700 540 900 300")
        time.sleep(1)
    say(f"  ({way}: not on screen: {' | '.join(choices)})")
    shot("missing")
    return False


def type_(text):
    sh("input text '" + text.replace(" ", "%s").replace("'", "") + "'")
    time.sleep(0.8)


def keyboard_away():
    if "mInputShown=true" in sh("dumpsys input_method"):
        sh("input keyevent KEYCODE_BACK")
        time.sleep(1)


def field(label, value):
    """Tasks.org's fields: the text is under its label."""
    n = find(label)
    if not n:
        return say(f"  ({way}: no field {label})")
    tap_at((n[3] + n[5]) / 2, n[6] + 48)
    type_(value)
    keyboard_away()


def start(package):
    sh(f"monkey -p {package} -c android.intent.category.LAUNCHER 1")
    time.sleep(4)


def sql(package, db, query):
    # A copy is read: root opening the app's own file would leave it
    # journals the app may not write.
    q = "/data/local/tmp/q"
    return sh(f"rm -rf {q}; mkdir {q}; cp /data/data/{package}/databases/{db}* {q}/; sqlite3 -separator ' | ' {q}/{db} \"{query}\"").strip()


def trust():
    """The run's own certificate authority among the system's."""
    adb("root")
    time.sleep(3)
    adb("wait-for-device")
    name = subprocess.run(["openssl", "x509", "-in", HEARTH / "ca.pem", "-noout", "-subject_hash_old"], capture_output=True, text=True).stdout.strip()
    adb("push", str(HEARTH / "ca.pem"), f"/data/local/tmp/{name}.0")
    store = "/system/etc/security/cacerts"
    sh(f"mkdir -p /data/local/tmp/ca && cp {store}/* /data/local/tmp/ca/ && cp /data/local/tmp/{name}.0 /data/local/tmp/ca/"
       f" && mount -t tmpfs tmpfs {store} && cp /data/local/tmp/ca/* {store}/ && chown root:root {store}/* && chmod 644 {store}/*"
       f" && chcon u:object_r:system_file:s0 {store} {store}/*")
    say("trusted:", sh(f"ls {store}/{name}.0").strip())


def until(what, ok, wait=90, every=4, nudge=None):
    """Waits for ok(); says whether it came."""
    end = time.time() + wait
    while time.time() < end:
        try:
            if ok():
                say(f"PASS {way}: {what}")
                return True
        except Exception:  # noqa: BLE001 (a screen or a read not ready yet)
            pass
        if nudge:
            nudge()
        time.sleep(every)
    say(f"FAIL {way}: {what}")
    shot("failed")
    return False


def on_hearth(lst):
    """What the app sent, judged on Hearth's side."""
    time.sleep(3)
    for t in tasks():
        if t["list"] == lst:
            say("  hearth:", json.dumps({k: t.get(k) for k in ("summary", "due", "priority", "rrule", "categories", "parent", "section", "status", "description")}, ensure_ascii=False))


# --- Tasks.org ------------------------------------------------------------

TASKS = "org.tasks"
ROWS = ("select t.title, datetime(t.dueDate/1000,'unixepoch'), t.importance, t.recurrence, t.completed > 0, "
        "(select group_concat(name) from tags where task = t._id), p.title, l.cdl_name "
        "from tasks t join caldav_tasks c on c.cd_task = t._id left join tasks p on p._id = t.parent "
        "left join caldav_lists l on l.cdl_uuid = c.cd_calendar where t.deleted = 0")


def tasksorg_rows():
    return sql(TASKS, "database", ROWS)


def tasksorg_sync():
    sh("am force-stop org.tasks")
    sh(f"monkey -p {TASKS} -c android.intent.category.LAUNCHER 1")
    time.sleep(6)
    sh("input swipe 540 700 540 1600 400")
    time.sleep(6)


def tasksorg_work(lst, name):
    """The same work in Tasks.org, whichever way its lists sync."""
    until("lists and tasks came down", lambda: all(x in tasksorg_rows() for x in ("Pay rent", "Plan trip", "Book hotel", "Buy milk")), nudge=tasksorg_sync)
    say(tasksorg_rows())
    say("  schema:", sql(TASKS, "database", "select name from sqlite_master where type='table'").replace("\n", " "))
    shot("list")
    # A task made there, weekly by its words, then its day, time, priority
    # and list on its own screen.
    sh("am start -a android.intent.action.PROCESS_TEXT -t text/plain -n org.tasks/com.todoroo.astrid.activity.ShareLinkActivity"
       " --es android.intent.extra.PROCESS_TEXT 'Ring Ben every week'")
    time.sleep(5)
    shot("new-task")
    if tap("No due date", scroll=False):
        time.sleep(1)
        shot("due")
        tap("Tomorrow", scroll=False)
        tap("9 AM", "9:00 AM", "09:00", wait=6, scroll=False)
        shot("due-set")
        tap("OK", "Save", "Done", wait=6, scroll=False)
    rounds = [n for n in dump() if n[2].endswith("RadioButton")]
    if rounds:
        tap_at((rounds[-1][3] + rounds[-1][5]) / 2, (rounds[-1][4] + rounds[-1][6]) / 2)
    if not find(name):
        # The list's row: the text after the icon called "list".
        icon = next((n for n in dump() if n[1] == "list"), None)
        if icon:
            tap_at(icon[5] + 60, (icon[4] + icon[6]) / 2)
            shot("lists")
            tap(name)
    shot("new-task-set")
    tap("Save", wait=8, scroll=False)
    time.sleep(2)
    # The repeating task completed: its box, left of its title.
    start(TASKS)
    n = find("Pay rent", part=True)
    if n:
        tap_at(70, (n[4] + n[6]) / 2)
    shot("completed")
    # A title changed.
    if tap("Buy milk", part=True):
        time.sleep(2)
        shot("edit")
        if tap("Buy milk", part=True, wait=6, scroll=False):
            sh("input keyevent KEYCODE_MOVE_END")
            type_(" and bread")
            keyboard_away()
        tap("Save", "save", wait=8, scroll=False)
    say(tasksorg_rows())
    before = datetime.date.today() + datetime.timedelta(days=1)
    mine = lambda s: next((t for t in tasks() if t["list"] == lst and t["summary"].startswith(s)), None)
    until("a task made there is on Hearth, with its time, repeat and priority",
          lambda: (t := next((t for t in tasks() if t["summary"].startswith("Ring Ben")), None)) and "T" in t["due"] and "WEEKLY" in t["rrule"] and t["priority"] == 1, nudge=tasksorg_sync)
    until("the repeating task moved a week on, its tag, section, priority and notes kept",
          lambda: (t := mine("Pay rent")) and t["due"][:10] == str(before + datetime.timedelta(days=7)) and t["categories"] == ["home"] and t["section"] == "Bills" and t["priority"] == 1 and t["description"] == "To the landlord", nudge=tasksorg_sync)
    until("the changed title is on Hearth", lambda: mine("Buy milk and bread"), nudge=tasksorg_sync)
    # And the other way again: a change on Hearth to a task the app has.
    t = mine("Book hotel")
    api("PATCH", f"/tasks/{t['list']}/{t['uri']}", {"etag": t["etag"], "task": {"summary": "Book the hotel"}})
    until("a later change on Hearth came down", lambda: "Book the hotel" in tasksorg_rows(), nudge=tasksorg_sync)
    say(tasksorg_rows())
    shot("end")
    on_hearth(lst)


def tasksorg(secret):
    global way
    way = "tasksorg"
    adb("install", "-r", "-g", str(APKS / "tasks.apk"), check=True)
    lst = seed(way)
    sh(f"monkey -p {TASKS} -c android.intent.category.LAUNCHER 1")
    time.sleep(8)
    shot("welcome")
    tap("Add account")
    shot("add-account")
    tap("CalDAV")
    shot("caldav")
    field("URL", f"{URL}/remote.php/dav/")
    field("User", USER)
    field("Password", secret)
    shot("filled")
    tap("Sign in")
    time.sleep(8)
    shot("signed-in")
    say("accounts:", sql(TASKS, "database", "select cda_name, cda_url, cda_error, cda_server_type from caldav_accounts"))
    tasksorg_work(lst, way)


# --- DAVx5 ----------------------------------------------------------------

DAV = "at.bitfire.davdroid"


def davx5_account(secret):
    """An account by DAVx5's own sign-in screen, its lists all chosen."""
    sh(f"am start -n {DAV}/.ui.setup.LoginActivity --es url {URL}/remote.php/dav/ --es username {USER} --es password {secret}")
    time.sleep(6)
    shot("login")
    for step in ("Continue", "Login", "Finish"):
        keyboard_away()
        tap(step, wait=40, scroll=False)
        time.sleep(5)
        shot(f"after-{step.lower()}")
    davx5_open()
    shot("collections")
    say("collections:", sql(DAV, "services.db", "select displayName, supportsVTODO, supportsVEVENT, sync, url from collection"))


def davx5_open():
    """The account's CalDAV page, past the first start's pages."""
    for i in range(14):
        if find("Synchronize now"):
            break
        if find("Tasks support"):
            shot("tasks-support")
        if find("ada@example.org"):
            tap("ada@example.org", wait=3, scroll=False)
        elif find("Next"):
            tap("Next", wait=3, scroll=False)
        else:
            start(DAV)
    else:
        shot("not-open")
    tap("CalDAV", wait=6, scroll=False)
    time.sleep(1)


def davx5_choose(name):
    """The list [name] ticked in DAVx5 (its switch beside it)."""
    davx5_open()
    # The lists come in while DAVx5 still asks Hearth for them.
    n = None
    for i in range(12):
        n = find(name)
        if n:
            break
        if i == 6:
            tap("Refresh list", wait=3, scroll=False)
        time.sleep(4)
    if n:
        boxes = [b for b in dump() if b[7] and b[4] <= (n[4] + n[6]) / 2 <= b[6]]
        if boxes:
            tap_at((boxes[-1][3] + boxes[-1][5]) / 2, (boxes[-1][4] + boxes[-1][6]) / 2)
    shot("chosen")
    say("collections:", sql(DAV, "services.db", "select displayName, supportsVTODO, sync from collection"))


def davx5_sync():
    start(DAV)
    davx5_open()
    tap("Synchronize now", wait=5, scroll=False)
    time.sleep(8)


def davx5_tasksorg(secret):
    global way, tasksorg_sync
    way = "davx5-tasksorg"
    # A phone that never had the account of the way before.
    adb("uninstall", TASKS)
    adb("install", "-r", "-g", str(APKS / "tasks.apk"), check=True)
    adb("install", "-r", "-g", str(APKS / "davx5.apk"), check=True)
    for p in ("READ_TASKS", "WRITE_TASKS"):
        sh(f"pm grant {DAV} org.tasks.permission.{p}")
    sh(f"dumpsys deviceidle whitelist +{DAV}")
    lst = seed(way)
    sh(f"monkey -p {TASKS} -c android.intent.category.LAUNCHER 1")
    time.sleep(6)
    tap("Continue without sync")
    davx5_account(secret)
    davx5_choose(way)
    own = tasksorg_sync

    def both():
        davx5_sync()
        own()

    tasksorg_sync = both
    try:
        tasksorg_work(lst, way)
    finally:
        tasksorg_sync = own


JTX = "at.techbee.jtx"
JTX_ROWS = ("select o.summary, datetime(o.due/1000,'unixepoch'), o.priority, o.rrule, o.status, o.percent, "
            "(select group_concat(text) from category where icalObjectId = o._id), "
            "(select group_concat(text) from relatedto where icalObjectId = o._id), c.displayname "
            "from icalobject o join collection c on c._id = o.collectionId where o.deleted = 0")


def jtx_db():
    return next((d for d in sh(f"ls /data/data/{JTX}/databases").split() if not d.endswith(("-wal", "-shm", "-journal"))), "jtx_database")


def jtx_tick(name):
    """The box beside [name] in jtx Board's list of tasks."""
    n = find(name, part=True)
    if not n:
        return say(f"  ({way}: no row {name})")
    far = lambda b: abs((b[4] + b[6]) / 2 - (n[4] + n[6]) / 2)
    boxes = sorted((b for b in dump() if b[7] and far(b) < 120), key=far)
    if boxes:
        tap_at((boxes[0][3] + boxes[0][5]) / 2, (boxes[0][4] + boxes[0][6]) / 2)


def stored(lst, name, secret):
    """The task [name] as Hearth keeps it, read as an app reads it."""
    t = next(t for t in tasks() if t["list"] == lst and t["summary"] == name)
    home = next(c for c in api("GET", "/tasks/lists")["lists"] if c["id"] == lst)["uri"]
    auth = base64.b64encode(f"{USER}:{secret}".encode()).decode()
    req = urllib.request.Request(f"{URL}/remote.php/dav/calendars/{USER}/{home}/{t['uri']}", headers={"Authorization": f"Basic {auth}"})
    with urllib.request.urlopen(req, context=TLS, timeout=30) as r:
        return r.read().decode()


def davx5_jtx(secret):
    global way
    way = "davx5-jtx"
    adb("uninstall", TASKS)
    adb("uninstall", DAV)
    adb("install", "-r", "-g", str(APKS / "jtx.apk"), check=True)
    adb("install", "-r", "-g", str(APKS / "davx5.apk"), check=True)
    for p in ("READ", "WRITE"):
        sh(f"pm grant {DAV} at.techbee.jtx.permission.{p}")
    sh(f"dumpsys deviceidle whitelist +{DAV}")
    lst = seed(way)
    sh(f"monkey -p {JTX} -c android.intent.category.LAUNCHER 1")
    time.sleep(6)
    shot("jtx-first")
    davx5_account(secret)
    davx5_choose(way)
    rows = lambda: sql(JTX, jtx_db(), JTX_ROWS)
    until("lists and tasks came down", lambda: all(x in rows() for x in ("Pay rent", "Plan trip", "Book hotel", "Buy milk")), nudge=davx5_sync)
    say(rows())
    sh(f"monkey -p {JTX} -c android.intent.category.LAUNCHER 1")
    time.sleep(5)
    for ok in ("OK", "Close", "Dismiss", "Not now"):
        tap(ok, wait=2, scroll=False)
    tap("Tasks", wait=8, scroll=False)
    shot("jtx-tasks")
    jtx_tick("Buy milk")
    shot("jtx-ticked")
    say(rows())
    until("a task ticked there is completed on Hearth", lambda: next(t for t in tasks() if t["list"] == lst and t["summary"] == "Buy milk")["status"] == "COMPLETED", nudge=davx5_sync)
    t = next(t for t in tasks() if t["list"] == lst and t["summary"] == "Book hotel")
    api("PATCH", f"/tasks/{t['list']}/{t['uri']}", {"etag": t["etag"], "task": {"summary": "Book the hotel"}})
    until("a later change on Hearth came down", lambda: "Book the hotel" in rows(), nudge=davx5_sync)
    # A repeating one finished there: said as it is, for the manual (jtx
    # Board keeps each time done apart, where Hearth moves the one task on).
    start(JTX)
    tap("Tasks", wait=8, scroll=False)
    jtx_tick("Pay rent")
    shot("jtx-repeat-ticked")
    for _ in range(3):
        davx5_sync()
    say(rows())
    say("  the repeating task on Hearth:\n" + stored(lst, "Pay rent", secret))
    on_hearth(lst)
    shot("end")


def main():
    trust()
    api("POST", "/auth/signin", {"login": USER, "password": PASSWORD})
    made = api("POST", "/me/app-passwords", {"name": "Task apps", "scope": "dav"})
    say("signed in; an app password for", made["loginName"])
    secret = made["secret"]
    # The app password opens CalDAV at the address the manual gives.
    req = urllib.request.Request(f"{URL}/remote.php/dav/", method="PROPFIND", headers={"Depth": "0", "Authorization": "Basic " + base64.b64encode(f"{USER}:{secret}".encode()).decode()})
    with urllib.request.urlopen(req, context=TLS, timeout=30) as r:
        say("caldav:", r.status)
    for run in (tasksorg, davx5_tasksorg, davx5_jtx):
        try:
            run(secret)
        except Exception:  # noqa: BLE001 (the other ways are still worth their run)
            say(f"FAIL {way}: stopped\n{traceback.format_exc()}")
            shot("stopped")
        (OUT / f"{way}-logcat.txt").write_text(adb("logcat", "-d", "-t", "4000"))
        adb("logcat", "-c")


main()
