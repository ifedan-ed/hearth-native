#!/usr/bin/env python3
"""The person's browser in the desktop end-to-end run: signs in to Hearth
as the run's temporary account and presses Allow or Cancel on a device
grant's page, through Hearth's web API (the calls the page itself makes).

    web.py URL USER PASSWORD_FILE allow|cancel VERIFY_URL

URL is Hearth's public address; the grant is the last part of VERIFY_URL
(".../connect/g_..."). Exits non-zero with Hearth's answer on any refusal.
Standard library only (run with python3 -I).
"""

import http.cookiejar
import json
import sys
import urllib.error
import urllib.request


def main(url, user, password_file, decision, verify_url):
    url = url.rstrip("/")
    with open(password_file) as f:
        password = f.read().strip()
    jar = http.cookiejar.CookieJar()
    opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))
    csrf = ""

    def call(method, path, body):
        nonlocal csrf
        req = urllib.request.Request(
            url + path,
            data=json.dumps(body).encode(),
            method=method,
            headers={"Content-Type": "application/json", "Origin": url, "X-CSRF-Token": csrf},
        )
        with opener.open(req, timeout=60) as resp:
            raw = resp.read()
        answer = json.loads(raw) if raw else {}
        if isinstance(answer, dict) and answer.get("csrf"):
            csrf = answer["csrf"]
        return answer

    call("POST", "/api/v1/auth/signin", {"login": user, "password": password})
    grant = verify_url.rstrip("/").rsplit("/", 1)[1]
    if decision == "allow":
        # A browser grant: Allow, nothing typed.
        call("POST", "/api/v1/security/device-grants/%s/connect" % grant, {})
    elif decision == "cancel":
        call("POST", "/api/v1/security/device-grants/%s/cancel" % grant, {})
    else:
        sys.exit("allow or cancel, not %r" % decision)


if __name__ == "__main__":
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    try:
        main(*sys.argv[1:])
    except urllib.error.HTTPError as e:
        sys.exit("%s %s: %s" % (e.code, e.reason, e.read().decode(errors="replace")))
