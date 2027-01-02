# Talk in the core (plan)

The part of Hearth Talk (docs/plans/native-everything.md, section 1)
that is not drawing: the person's keys, the chats kept on the device,
sending, the live events and calls' keys, in the shared Rust core, so the
SwiftUI and Compose apps only draw. Branch talk-core; crates/talk, the
Talk part of crates/ffi, and the stand-in's Talk.

## 1. The crypto is Hearth's own

Hearth's Talk is end-to-end encrypted by Hearth's Rust crypto crate
(projects/hearth, crypt/core, `hearth-crypt`: talk.rs, wrap.rs,
identity.rs, stream.rs; formats in Hearth's docs/talk-format.md). The web
runs the same crate as WebAssembly (crypt/wasm, `WasmTalk`). The core
links that crate unchanged, so a message, a wrap or an attachment the web
seals is the same bytes the core opens, by construction rather than by a
second implementation:

- core/crates/crypt is a verbatim copy of Hearth's crypt/core at the
  commit named in core/crates/crypt/HEARTH_REV, refreshed only by
  tools/crypt/sync.sh (never edited here). The copy, not a git
  dependency: Hearth's repository is private, and the public mirror's
  builds and the pinned cargo container see only this checkout.
  ci/crypt-check.sh compares the copy with Hearth's at that commit.
- Cross tests prove it with the web's actual code: tools/crypt/web-vectors.mjs
  runs Hearth's WebAssembly build in Node (built from Hearth's own
  Dockerfile stage, crypt-pkg) and writes
  core/crates/talk/tests/web-vectors.json (made-up people, rooms and
  text, never real data); the core's tests open every web-sealed message,
  wrap, PRF wrap and attachment, and seal their own, which
  tools/crypt/web-check.mjs opens with the web's code again.

## 2. The person's key

As the web (Hearth's web/src/screens/talk/worker.ts):

1. Kept: the unlock key, base64, in the platform's secret store through
   the existing SecretStore (Keychain with the shared group, Android's
   sealed file), under `talk.unlock.<user>`, with the session's device
   tag (`talk.tag.<user>`). A different tag from Hearth (a new sign-in)
   drops it and starts again, as the web does.
2. Passkey: a passkey that gives WebAuthn's PRF output opens the
   person's PRF wrap (talk-identities' `wraps`, matched by the SHA-256 of
   the credential id). The sealed copy is never asked for then.
3. Hearth's sealed copy: talk-unlock (each release is in Hearth's audit
   log). Then the passkey's wrap is added when a PRF output is at hand
   (talk-prf-wrap), so the next device opens by passkey alone.
4. No keys yet (talk-rooms' `me.ready` false): the core makes the
   identity (pgen 1) and posts it (talk-keys), keeping the sealed copy
   as Hearth's setting for new keys says (`newKeysSealedCopy`).

Signing out and a remote wipe take every key of Talk out of the secret
store (the unlock key, the tag, the device key: room keys sealed under it
never open again) along with the account's store.

Room keys are opened from their wraps after each generation's signature
and commitment check (Keyring::open_generation) and kept in the store
sealed with AES-256-GCM under a device key (32 random bytes) kept in the
secret store (`talk.device.<user>`), never in the clear on disk; the next
start opens them without X-Wing. People's signing keys are public and
kept as they are, with the fingerprint first seen (a change is recorded
on the room, never a block, as the web).

## 3. What the store holds, and the clear text (decided)

Tables (migration 0005_talk.sql): talk_rooms, talk_members,
talk_messages, talk_reactions, talk_room_keys (sealed), talk_signers,
talk_outbox, talk_state.

Decision: the store holds messages as Hearth sends them, sealed; never
their clear text. A message is opened when it is read (one HKDF, one
AES-GCM, one Ed25519 check), and the opened rows are kept in memory for
the life of the process only.

Why:
- A phone's files are read by backups, by a lost unlocked phone's
  forensics and by anything that copies the app's container. Sealed rows
  plus keys in the Keychain/Keystore make the store worth nothing
  without the device's secret store, which is the threat model Hearth
  wrote for the browser (IndexedDB holds only sealed keys and messages).
- It costs little: opening 50 messages measured under 5 ms in the
  budget tests (section 7), inside the 100 ms budget with room to spare;
  the chat list opens one message per room.
- Nothing needs the clear text at rest: the list's search is by name
  (rooms' names are not secret to Hearth either), notifications open the
  message from the store with the same keys.
- SQLCipher instead (an encrypted store with clear text inside) would add
  a second crypto library and a native build for each platform for no
  gain over this.

Reactions, edits and deletions are folded into the message they name when
opened (the newest per person and emoji wins, as the web's fold), so the
list of reactions is computed per page.

## 4. Sync, the stream, sending

- talk-rooms (with keysAfter, the last key number kept) gives rooms, new
  room key wraps, the signers, key requests: the store is updated in one
  transaction, new wraps opened, pending members answered with every
  generation this device holds (talk-answer-keys), as the web.
- A chat: talk-messages pages (newest first from Hearth, 50 at a time),
  kept by seq; `before` pages older on scroll.
- Hearth's /events stream (server-sent events, type `talk`): message,
  read, typing, presence, room, keys, call. A message carries its sealed
  bytes and the signer, so nothing is fetched to show it. After a
  dropped stream the core catches up with talk-rooms and the open chat's
  latest page. The app is told by an observer: one call per room
  changed.
- Sending is optimistic: the message is sealed and written to the
  outbox and the room's rows in one transaction, the observer is told
  (the bubble shows from the store), then it is posted in order per
  room. A failed network leaves it in the outbox; it goes when Hearth
  answers again (the next sync, the stream's hello). A refusal (4xx)
  marks it failed (retry or discard). A `talk_stale_keys` refusal (a
  member left meanwhile) reseals it in the next generation, once. A
  room without a generation (new) or with `rotate` set makes the next
  generation first, wrapped for every member with keys
  (talk-people-keys), as the web.
- Read marks: talk-read up to the newest message on screen; a
  message's ticks are Sent (numbered) and Read (a direct chat's peerRead,
  a group's members' read points from talk-room and "read" events).
  Hearth has no "delivered" state, so there are two ticks, not three.
- The list's `msgs` total counts top-level written messages. A live
  message can carry the total `n` through that sequence, so a later
  arrival can include messages still on their way. A read event's
  `n` gives the number covered. Older servers leave `n` off messages,
  so count each newer top-level message once until the list refreshes.
- Typing: talk-typing at most every 3 s; others' typing kept for 6 s.
- Muted: kept on the device only (Hearth has no mute yet; open question).

## 5. Attachments and voice notes

A file, a photo or a voice note is a sealed stream (Hearth's format,
64 KiB chunks, a fresh file key) uploaded to the room
(talk-put-attachment), its id and key in the message's payload, as the
web's `file`, `pic` and `voice`. The sealed file is written to the
account's staging folder first, so the upload survives the app stopping;
it is sent with the transport the transfers use (a file streamed from
disk), from the outbox like a message. Downloads are fetched sealed to the
cache and opened to a plain file in the account's Talk cache, which the
app shows; the cache is removed with the account.

Voice notes: the web records audio/webm (Chrome, Firefox) or audio/mp4
with AAC (Safari) and labels the type. The apps record AAC in audio/mp4,
which every browser plays; Android plays audio/webm natively; Apple's
players do not read WebM.

Decided by main (2026-12-03), both built:
- Not a server copy: Hearth cannot make an m4a of a voice note, because it
  never holds the key (end-to-end).
- Hearth's web records audio/mp4 (AAC) first wherever the browser does
  (Hearth's web/src/screens/talk/voicetype.ts; branch talk-voip), WebM
  only where MP4 is not recorded (Firefox), so new notes play everywhere.
- On Apple, the core repackages older WebM notes (src/voice.rs): it reads
  the WebM container and writes the same audio packets into CAF, which
  AVAudioPlayer and AVAudioFile read. No decoding, no codec library.
  `attachment` gives Apple the .caf (the core's `plays_webm` is false on
  ios, ipados and macos); `voice_playable(path)` does the same for a file
  the app holds. Proof: a real recording by Chrome's MediaRecorder
  (tools/talk/web-voice.mjs, the fake microphone's tone) is repackaged by
  tests/voice.rs (in the apple workflow's core job, ci/apple/build-core.sh),
  and the quick job plays the result on an iPhone simulator
  (ci/apple/voice-probe.sh: AVAudioPlayer's length, every frame decoded
  by AVAudioFile, not silence).

## 5b. Calls that ring a closed app (a Hearth change)

Built in Hearth's branch talk-voip (for main to merge and deploy); before
it, Hearth sent no call push and push-register took no kind. What it
does:
- push-register with a kind (`voip` beside the ordinary one): the PushKit
  token on Apple (sent to APNs with the topic `<bundle>.voip` and push type
  `voip`), the FCM token on Android;
- on talk-call-start, a push to each member's devices straight from
  Hearth (APNs VoIP; FCM high-priority data message), never through Expo
  or any relay, carrying only the room, the call and the caller's name
  (no key: the app joins and opens the key from the room as now);
- a cancel push when the call ends or is answered elsewhere.
PUSH_APNS_VOIP_TOPIC is com.danvics.hearth.talk.voip. Live since
2026-12-03 (Hearth main, talk-voip). The core:
- `Talk.register_push(token, apns_environment)`: the VoIP token with
  Hearth (push-register, kind voip; platform `ios` on every Apple
  platform, `android` otherwise; the environment only on Apple). Call it
  after each sign-in and whenever the platform gives a new token.
- `call_push(payload) -> CallPush?` (a free function, so PushKit's
  handler reports the call before anything else): the room, the call, the
  caller, video and the state (Ring, Answered, End) from APNs' JSON or
  FCM's data map; None for any other push.
- The stand-in records the tokens and pushes Ben's calls to the VoIP ones
  in Hearth's APNs format (`POST /standin/talk/push` lists them).

Mute stays on the device for now (Hearth has no mute; a muted room still
pushes).

## 6. Calls

As the web (Hearth's docs/talk-format.md, "Calls"): a call's media key is
32 random bytes sealed in a `call` notice (kind 5), so only the room's
members open it. Start: the notice is sealed and sent (a new generation
first when due), then talk-call-start with its seq gives LiveKit's address
and token. Join: the key is read from the notice at the call's keySeq (or
startSeq), from the store or fetched, then talk-call-join. A `callkey`
notice (someone taken out) gives the next key and its index; a `rekey`
event makes this device seal one when it is in the call. The apps hand
the raw key to LiveKit's frame encryption as a shared key. The native SDKs
derive from the raw bytes with PBKDF2 (salt "LKFrameEncryptionKey", 100,000
rounds, SHA-256), so they must be given the bytes, not a string of them.
The web imports the same bytes for PBKDF2 since 2027-01-01; before that it
used HKDF, and web and phones could not open each other's sound or pictures.

## 7. The interface the apps call (UniFFI, agreed with the apps builder)

One library, HearthCore, holds Talk beside the rest (the Talk app links
the same XCFramework and .so; Files' code is in it but never run).
Splitting a Talk-only build by cargo features is a later step if the
size calls for it.

`Hearth.talk(observer: TalkObserver) -> Talk`: the signed-in account's
Talk (CoreError.SignedOut without one). Reads are synchronous from the
store; anything on the network is async.

Records:

- TalkKeyState: Ready | NeedsPasskey (Hearth's sealed copy is off and
  this device holds no key: offer the passkey) | Unavailable (offline
  with no key yet).
- TalkRoom { id: i64, kind: Direct|Group|Own, name, picture: i64 (version, 0 none),
  peer: Option<TalkPerson>, last: Option<TalkPreview>, last_at_ms,
  unread: u32, pinned, muted, typing: Vec<String>, online: bool,
  call: Option<TalkCall>, members: u32 }
- TalkPreview { sender_name: Option<String> (groups), own, kind:
  TalkKind, text, duration_ms, status: TalkStatus }
- TalkKind: Text, Photo, Video, File, Voice, Sticker, Gif, Xkcd, Card,
  Call, Notice, Deleted, Unreadable
- TalkMessage { key: String (stable: the client id, also while
  sending), seq: i64 (0 until Hearth numbers it), room_id, sender_id,
  sender_name, own, bot: bool (Copilot's answer), sent_at_ms, body:
  TalkBody, reply_to: Option<TalkQuote>, reactions: Vec<TalkReaction>,
  status: TalkStatus, edited: bool, can_delete_for_everyone: bool }
- TalkBody: Text{text} | Photo{media, caption} | Video{media, caption}
  | File{media, caption} | Voice{media, duration_ms, waveform: Vec<u8>}
  | Sticker{media} | Gif{url, width, height, title} | Xkcd{media, num,
  title, alt} | Card{kind, title, sub, url} | Call{has_video} |
  Notice{line} | Deleted | Unreadable (has_video and line, not video
  and text: C#'s records would clash with the Video and Text cases)
- TalkMedia { mime, name, size: i64, width: u32, height: u32 }: the
  key stays in the core; the bytes come from `attachment`.
- TalkQuote { seq, sender_name, text }
- TalkReaction { emoji, count: u32, mine: bool }
- TalkStatus: Sending | Sent | Read | Failed{reason}
- TalkPerson { user_id, name, username }
- TalkCall { id, video, started_by, joined: Vec<i64>, active: bool }
- CallJoin { call_id, room_id, url, token, key: Vec<u8>, key_index:
  u32, video }
- CallInvite { call_id, room_id, caller_id, caller_name, video }

Talk's methods:

- key_state() -> TalkKeyState; open() async -> TalkKeyState (unlock
  from what is kept, else Hearth's sealed copy, else set up; then sync);
  passkey_request() -> PasskeyRequest (a WebAuthn request with the PRF
  input, for the platform's passkey API); unlock_with_passkey(credential_id
  (base64url), prf_output: Vec<u8>) async -> TalkKeyState;
  add_passkey_unlock(credential_id, prf_output) async.
- start() / stop(): the live stream, while the app is in the foreground.
- rooms() -> Vec<TalkRoom> (pinned first, then newest); room(id);
  search_rooms(query); unread_total() -> u32; sync_rooms() async.
- messages(room_id, before_seq: Option<i64>, limit: u32) ->
  Vec<TalkMessage> (newest last; pending sends after the newest);
  sync_room(room_id) async; load_older(room_id) async -> bool (more).
- send_text(room_id, text, reply_to: Option<String>) -> TalkMessage;
  send_file(room_id, path, mime, name, width, height, caption,
  reply_to) -> TalkMessage (photos, videos, files: the core seals and
  uploads); send_voice(room_id, path, mime, duration_ms, waveform) ->
  TalkMessage; send_xkcd(room_id, num) async; xkcd(query) async ->
  Vec<TalkComic>.
- edit(room_id, key, text); react(room_id, key, emoji) (toggles);
  delete(room_id, key, for_everyone); retry(room_id, key);
  discard(room_id, key); forward(room_id, key, to: Vec<i64>) async.
- read_visible(room_id, seq) acknowledges through a foreground bubble.
  mark_read(room_id) is the explicit whole-chat action.
- typing(room_id); set_pinned(room_id, on) async;
  set_muted(room_id, on); set_away(away) async.
- attachment(room_id, key) async -> String (a plain file's path);
  picture(room_id) async -> Option<String> (the room's picture, cached
  per version; people have no pictures in Hearth's API: initials).
- people(query) async -> Vec<TalkPerson>; open_direct(user_id) async ->
  i64; create_group(name, user_ids) async -> i64.
- start_call(room_id, video) async -> CallJoin; join_call(room_id,
  call_id) async -> CallJoin; decline_call(room_id, call_id) async.

TalkObserver tells the app to fetch the open page with stream_resumed().
Its other callbacks include rooms_changed(), room_changed(room_id),
typing(room_id, names); call_incoming(CallInvite); call_changed(room_id,
call_id, active); call_key(call_id, key, key_index); key_state(state).

Not in this round (open): VoIP push registration (Hearth sends no VoIP
push yet), stickers from packs (Hearth lists no packs through the API
the apps can use), GIFs (GIPHY's key is the server's), Copilot in a chat,
threads (web only, as decided).

## 7b. One sign-in for both apps (the app handoff)

Approved by main (2026-12-03). The Hearth app, signed in, calls
`Hearth.app_handoff("talk") -> code` (Hearth's POST /auth/app-handoff,
Hearth branch app-handoff: 256 random bits, once, 60 seconds) and hands
the code to Hearth Talk on the device; Talk calls
`Hearth.sign_in_handoff(code) -> SignInStep`
(/auth/app-handoff/exchange), which keeps a session of Talk's own in
Talk's own secret store like any sign-in. Hearth's sign-out, or ending
its session from the sessions list, ends Talk's (Talk hears 401
unauthorized, so CoreObserver.signed_out); Talk's sign-out ends only
Talk's. The two operations are in core/api/openapi.json from Hearth's
branch (added beside the pinned copy; they reach live with its merge).
The stand-in does the same (tests/talk.rs, talk_signed_in_by_hearth).

## 8. Budgets (tests that fail)

- The chat list from the store, 200 rooms each with a last message:
  under 100 ms (opened and folded).
- A chat's last 50 messages from the store, opened, with reactions
  folded: under 100 ms.
- A send shown (sealed, in the outbox and the store, the observer told):
  under 16 ms.
- 10,000 messages in a room: any page of 50 by seq under 100 ms.

## 9. The stand-in

core/crates/standin serves Talk for the apps' UI tests: talk-rooms,
talk-room, talk-messages, talk-send, talk-read, talk-typing,
talk-favourite, talk-unlock, talk-identities, talk-keys, talk-people-keys,
talk-put-attachment, talk-attachment, talk-call-start, talk-call-join,
talk-call-decline, and the events stream. Its seed people have Talk keys
made at start; a second person (Ben) answers a message sent to him with
one of his own, sealed with his keys, and calls when asked, so a test sees
an incoming call.

## 10. Standard rooms (2026-12-04)

Hearth's docs/plans/talk-standard.md (approved by Maintainer 2026-12-04): a
room is Encrypted (everything above) or Standard, which Hearth can read;
fixed when made (`standard` on each room of talk-rooms, and on
talk-create-room).

- The format: crates/talk/src/plain.rs reads and writes a Standard room's
  message, magic `HRTC`, the sealed header's 54 bytes (generation and
  pgen 0; the sender read as signed: 0 the server, below 0 a guest) and
  the payload's JSON as it is. Built byte for byte as Hearth's
  talk.PlainMessage (its tests hold bytes Hearth's Go wrote). The store
  keeps these bytes as it keeps sealed ones; view.rs opens a message by
  its magic, so a Standard room reads (and sends) while the person's
  Talk keys are locked on this device.
- Sending: send.rs writes a Standard room's messages unsealed with
  generation 0: no generation made, nothing to rotate, no copies. Edits,
  deletions, reactions, replies and call notices go the same way.
- Who wrote it: a message from sender 0 or a guest carries its name
  (`botName`, `from`); the core shows it, `bot` and `guest` set, and a
  bot's `failed` as a refusal. A member's message is always shown under
  the member's own name, whatever its payload says. A run of messages
  ends where the name changes, as the server writes as one sender.
- Polls (`poll`: question and options): the options' votes are the
  message's reactions with the keycaps 1️⃣ to 9️⃣ and 🔟, counted in the
  core; a vote is a reaction (`react`). An option past the tenth is shown
  and cannot be voted for.
- The Copilot in a Standard room is Hearth's (it reads the chat): the
  apps send the question as any message; Hearth's "typing" with
  `bot: "copilot"` shows as "Copilot" typing. The apps have no Copilot
  of their own to switch off there.
- The apps: the kind's choice when making a chat (Encrypted for one
  person, Standard for a group, unless picked otherwise), New group on
  both, the open lock beside a Standard room's name in the list and the
  header, the writer's name with a bot mark or "Guest" over a run no
  member wrote.
- The stand-in: Standard rooms as Hearth keeps them (the kind's default,
  unsealed messages refused in an Encrypted room and the other way, a
  member's message posing as a bot refused), the Copilot answering
  "@Copilot", and `POST /standin/talk/bots` for a webhook's line, a
  guest's, a poll with a vote and a refusal (tests/talk.rs,
  standard_room_end_to_end).
