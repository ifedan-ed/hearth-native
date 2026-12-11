// The live walk's server side: after each thing done in the app, a flow
// asks Hearth itself, as the walk's account, whether it happened
// (runScript: {file: ../../api.js, env: {CHECK: ..., ...}}). "Made" means
// Hearth has it; "deleted" means Hearth no longer does. A check that does
// not hold fails the flow with what Hearth answered.
//
// From the run (maestro -e, written by seed.py): ORIGIN, TOKEN_A (the
// account the app is signed in as), TOKEN_B (the other person).
// Per call:
//   CHECK  what to ask or do (the cases below)
//   AS     "B" to ask as the other person (default: the app's account)
//   FILE, NAME, TEXT, IN, WANT  the case's own values
//
// The app sends some changes a moment after the screen shows them (its
// queue of changes made offline or just now), so every check asks again
// for up to WAIT_MS before it fails.

var WAIT_MS = 45000;
var token = (typeof AS !== 'undefined' && AS === 'B') ? TOKEN_B : TOKEN_A;
var headers = { 'Authorization': 'Bearer ' + token, 'X-Hearth-Client': 'app', 'X-Hearth-App': 'walk/1' };

function get(path) {
  var r = http.get(ORIGIN + '/api/v1' + path, { headers: headers });
  return { status: r.status, body: r.body, json: r.status === 200 && r.body ? json(r.body) : null };
}

function send(method, path, body) {
  var h = { 'Authorization': headers['Authorization'], 'X-Hearth-Client': 'app', 'X-Hearth-App': 'walk/1', 'Content-Type': 'application/json' };
  var r = http.request(ORIGIN + '/api/v1' + path, { method: method, headers: h, body: body === undefined ? '' : JSON.stringify(body) });
  if (r.status >= 300) throw new Error(method + ' ' + path + ': ' + r.status + ' ' + r.body);
  return r.body ? json(r.body) : null;
}

// No timers in a flow's script: the wait between two asks is a busy one.
function pause(ms) { var end = Date.now() + ms; while (Date.now() < end) { } }

// Asks until ok(answer) holds; fails with `what` and the last answer.
function until(what, ask, ok) {
  var end = Date.now() + WAIT_MS, last;
  for (;;) {
    last = ask();
    if (ok(last)) return last;
    if (Date.now() > end) throw new Error(what + ': Hearth says ' + JSON.stringify(last).slice(0, 600));
    pause(1000);
  }
}

function q(s) { return encodeURIComponent(s); }
function stat(path) { var r = get('/files/stat?path=' + q(path)); return { status: r.status, item: r.json }; }

// Every page of the account's notes with its notebook and section.
function notes() {
  var out = [];
  var books = get('/notes/notebooks').json.notebooks;
  for (var i = 0; i < books.length; i++) {
    for (var j = 0; j < books[i].sections.length; j++) {
      var s = books[i].sections[j];
      var pages = get('/notes/sections/' + s.id + '/pages').json.pages;
      for (var k = 0; k < pages.length; k++) out.push({ id: pages[k].id, title: pages[k].title, notebook: books[i].name, section: s.name });
    }
  }
  return out;
}
function notesNamed(title) { return notes().filter(function (n) { return n.title === title; }); }

function tasks() { return get('/tasks').json.tasks; }
function tasksNamed(summary) { return tasks().filter(function (t) { return t.summary === summary; }); }

function chats() { return get('/copilot/chats?limit=100').json.chats; }

// --- Talk ---
// Base64 as Hearth's JSON carries bytes; the walk's texts are ASCII.
var B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
function b64encode(bytes) {
  var out = '';
  for (var i = 0; i < bytes.length; i += 3) {
    var a = bytes[i], b = i + 1 < bytes.length ? bytes[i + 1] : 0, c = i + 2 < bytes.length ? bytes[i + 2] : 0;
    out += B64[a >> 2] + B64[((a & 3) << 4) | (b >> 4)];
    out += i + 1 < bytes.length ? B64[((b & 15) << 2) | (c >> 6)] : '=';
    out += i + 2 < bytes.length ? B64[c & 63] : '=';
  }
  return out;
}
function b64decode(text) {
  var bytes = [], clean = text.replace(/=+$/, '');
  for (var i = 0; i < clean.length; i += 4) {
    var n = [0, 0, 0, 0];
    for (var j = 0; j < 4; j++) n[j] = i + j < clean.length ? B64.indexOf(clean[i + j]) : 0;
    bytes.push((n[0] << 2) | (n[1] >> 4));
    if (i + 2 < clean.length) bytes.push(((n[1] & 15) << 4) | (n[2] >> 2));
    if (i + 3 < clean.length) bytes.push(((n[2] & 3) << 6) | n[3]);
  }
  return bytes;
}

function talkRooms() { return get('/talk/rooms').json.rooms; }
// The chat called NAME: a group by its name, a direct chat by the other
// person's name; KIND "standard" or "encrypted" picks between two direct
// chats with the same person.
function talkRoom(name, kind) {
  var found = talkRooms().filter(function (r) {
    var called = r.kind === 'direct' ? (r.peer ? r.peer.displayName : '') : r.name;
    if (called !== name) return false;
    if (kind === 'standard') return r.standard === true;
    if (kind === 'encrypted') return r.standard !== true;
    return true;
  });
  return found.length ? found[0] : null;
}
// A Standard chat's messages as Hearth keeps them (unsealed): each one's
// kind, the message it refers to and its payload. A sealed message's
// payload is null (Hearth cannot read it; nor can this script).
function talkMessages(room) {
  var page = get('/talk/rooms/' + room + '/messages?limit=200').json;
  return page.messages.map(function (m) {
    var bytes = b64decode(m.body), payload = null;
    if (bytes[0] === 72 && bytes[1] === 82 && bytes[2] === 84 && bytes[3] === 67) {
      var text = '';
      for (var i = 54; i < bytes.length; i++) text += String.fromCharCode(bytes[i]);
      try { payload = JSON.parse(decodeURIComponent(escape(text))); } catch (e) { payload = { unread: text }; }
    }
    var ref = 0;
    for (var k = 30; k < 38; k++) ref = ref * 256 + bytes[k];
    return { seq: m.seq, sender: m.sender, kind: m.kind, ref: ref, payload: payload };
  });
}
// A Standard chat's message written as the caller (the other person
// answering from elsewhere): the 54-byte header, then the payload's JSON.
function talkSay(room, sender, text, payload) {
  var bytes = [72, 82, 84, 67, 1, 1];
  function be(n, width) { var out = []; for (var i = width - 1; i >= 0; i--) out.push(Math.floor(n / Math.pow(256, i)) % 256); return out; }
  bytes = bytes.concat(be(room, 8), be(0, 4), be(sender, 8), be(0, 4), be(0, 8));
  for (var i = 0; i < 16; i++) bytes.push(Math.floor(Math.random() * 256));
  // ASCII only: the body's bytes are its characters' codes.
  var body = JSON.stringify(payload || { v: 1, text: text });
  for (var j = 0; j < body.length; j++) bytes.push(body.charCodeAt(j));
  return send('POST', '/talk/rooms/' + room + '/messages', { body: b64encode(bytes) });
}
function kindOf() { return typeof KIND !== 'undefined' ? KIND : ''; }

switch (CHECK) {
  // --- Files ---
  case 'file-exists':
    until(FILE + ' exists', function () { return stat(FILE); }, function (r) { return r.status === 200; });
    break;
  case 'file-says':
    // FILE's words are TEXT.
    until(FILE + ' says "' + TEXT + '"', function () { return http.get(ORIGIN + '/api/v1/files/content?path=' + encodeURIComponent(FILE), { headers: headers }); },
      function (r) { return r.status === 200 && r.body === TEXT; });
    break;
  case 'file-gone':
    until(FILE + ' is gone', function () { return stat(FILE); }, function (r) { return r.status === 404; });
    break;
  case 'pdf-signed-in-field':
    // FILE, a locked form, holds the value typed (NAME's field, TEXT) and
    // its signature in its own signature field, as Hearth reads them.
    until(FILE + ' signed in its field', function () {
      var st = stat(FILE); if (st.status !== 200) return null;
      return { fields: get('/pdf/' + st.item.id + '/fields').json, needs: get('/pdf/' + st.item.id + '/needs').json };
    }, function (r) {
      if (!r || !r.fields || !r.needs) return false;
      var typed = r.fields.fields.some(function (f) { return f.name === NAME && String(f.value) === TEXT; });
      var sig = r.needs.fields.some(function (f) { return f.type === 'signature' && f.filled; }) ||
        (r.needs.signatures || []).some(function (x) { return x.signed; });
      return typed && sig;
    });
    break;
  case 'file-favourite':
    until(FILE + ' favourite ' + WANT, function () { return stat(FILE); },
      function (r) { return r.status === 200 && String(r.item.favourite) === WANT; });
    break;
  case 'file-size-at-least':
    until(FILE + ' holds at least ' + WANT + ' bytes', function () { return stat(FILE); },
      function (r) { return r.status === 200 && r.item.size >= Number(WANT); });
    break;
  case 'share-link-exists':
    until(FILE + ' has a link', function () { return get('/shares?path=' + q(FILE)).json; },
      function (r) { return r && r.shares.some(function (s) { return s.type === 'link'; }); });
    break;
  case 'share-link-gone':
    until(FILE + ' has no link', function () { return get('/shares?path=' + q(FILE)).json; },
      function (r) { return r && !r.shares.some(function (s) { return s.type === 'link'; }); });
    break;
  case 'shared-with':
    until(FILE + ' shared with ' + NAME, function () { return get('/shares?path=' + q(FILE)).json; },
      function (r) { return r && r.shares.some(function (s) { return s.type === 'user' && s.with === NAME; }); });
    break;
  case 'with-me':
    until(NAME + ' is shared with the account', function () { return get('/shares/with-me').json; },
      function (r) { return r && r.shares.some(function (s) { return s.name === NAME; }); });
    break;
  case 'file-make':
    // A change made elsewhere (the web, another device): a small text file.
    http.request(ORIGIN + '/api/v1/files/content?path=' + q(FILE) + '&overwrite=true',
      { method: 'PUT', headers: { 'Authorization': headers['Authorization'], 'X-Hearth-Client': 'app', 'Content-Type': 'application/octet-stream' }, body: TEXT });
    break;

  case 'trash-has':
    until(NAME + ' is in the trash', function () { return get('/trash').json; },
      function (r) { return r && r.items.some(function (t) { return t.name === NAME; }); });
    break;
  case 'trash-lacks':
    until(NAME + ' is not in the trash', function () { return get('/trash').json; },
      function (r) { return r && !r.items.some(function (t) { return t.name === NAME; }); });
    break;

  // --- Notes ---
  case 'note-exists':
    until('note ' + NAME + ' exists', function () { return notesNamed(NAME); }, function (r) { return r.length === 1; });
    break;
  case 'note-in':
    until('note ' + NAME + ' is in ' + IN, function () { return notesNamed(NAME); },
      function (r) { return r.length === 1 && (r[0].section === IN || r[0].notebook === IN); });
    break;
  case 'note-gone':
    until('note ' + NAME + ' is gone', function () { return notesNamed(NAME); }, function (r) { return r.length === 0; });
    break;
  case 'note-says':
    until('note ' + NAME + ' says ' + TEXT, function () {
      var n = notesNamed(NAME);
      return n.length === 1 ? get('/notes/pages/' + q(n[0].id)).body : '';
    }, function (body) { return body.indexOf(TEXT) >= 0; });
    break;
  case 'note-has':
    // Every one of TEXT's parts (";;" between them) is in the page as
    // Hearth stores it: node names in quotes ("table"), words as written.
    // (Of the notes of that name, one that has them all: the iPhone flow
    // copies the words from a note of the same name, so Hearth names the
    // pasted one "NAME (2)": a name with Hearth's number after it counts.)
    until('note ' + NAME + ' has ' + TEXT, function () {
      return notes().filter(function (n) { return n.title === NAME || n.title.indexOf(NAME + ' (') === 0; }).map(function (n) { return get('/notes/pages/' + q(n.id)).body; });
    }, function (bodies) {
      // LACKS (optional, ";;" between its parts): none of them is there.
      var lacks = typeof LACKS === 'undefined' || !LACKS ? [] : LACKS.split(';;');
      return bodies.some(function (body) {
        return TEXT.split(';;').every(function (t) { return body.indexOf(t) >= 0; }) &&
          lacks.every(function (t) { return body.indexOf(t) < 0; });
      });
    });
    break;
  case 'note-folder-exists':
    until('notes folder ' + NAME + ' exists', function () { return get('/notes/notebooks').json.notebooks; },
      function (b) { return b.some(function (x) { return x.name === NAME || x.sections.some(function (s) { return s.name === NAME; }); }); });
    break;
  case 'note-folder-gone':
    until('notes folder ' + NAME + ' is gone', function () { return get('/notes/notebooks').json.notebooks; },
      function (b) { return !b.some(function (x) { return x.name === NAME || x.sections.some(function (s) { return s.name === NAME; }); }); });
    break;

  // --- Tasks ---
  case 'task-exists':
    until('task ' + NAME + ' exists', function () { return tasksNamed(NAME); }, function (r) { return r.length === 1; });
    break;
  case 'task-done':
    until('task ' + NAME + ' is completed', function () { return tasksNamed(NAME); },
      function (r) { return r.length === 1 && r[0].status === 'COMPLETED'; });
    break;
  case 'task-gone':
    until('task ' + NAME + ' is gone', function () { return tasksNamed(NAME); }, function (r) { return r.length === 0; });
    break;
  case 'task-says':
    until('task ' + NAME + ' notes say ' + TEXT, function () { return tasksNamed(NAME); },
      function (r) { return r.length === 1 && (r[0].description || '').indexOf(TEXT) >= 0; });
    break;
  case 'task-priority':
    until('task ' + NAME + ' has priority ' + WANT, function () { return tasksNamed(NAME); },
      function (r) { return r.length === 1 && String(r[0].priority) === WANT; });
    break;

  // --- Copilot ---
  case 'chats-count':
    until(WANT + ' Copilot chats', chats, function (r) { return String(r.length) === WANT; });
    break;
  case 'chat-titled':
    until('a Copilot chat named ' + NAME, chats, function (r) { return r.some(function (c) { return c.title === NAME; }); });
    break;
  case 'chat-turns-at-least':
    until('the newest chat has at least ' + WANT + ' turns', function () {
      var c = chats();
      return c.length ? get('/copilot/chats/' + c[0].id).json.turns.length : 0;
    }, function (n) { return n >= Number(WANT); });
    break;

  // --- The Library ---
  case 'library-has':
    until('the Library holds ' + NAME, function () { return get('/reader/library').body || ''; },
      function (body) { return body.indexOf(NAME) >= 0; });
    break;
  case 'library-lacks':
    until('the Library no longer holds ' + NAME, function () { return get('/reader/library').body || ''; },
      function (body) { return body.indexOf(NAME) < 0; });
    break;

  // --- The bell ---
  case 'notify':
    // The other person shares a new folder with the app's account: Hearth
    // tells the account (a notification, and the bell's count).
    send('POST', '/files/folder', { path: FILE });
    send('POST', '/shares', { path: FILE, type: 'user', withId: Number(WANT), permissions: 1 });
    break;
  case 'bell-count':
    // The account's bell holds WANT notifications on Hearth.
    // With TEXT: only those whose words hold it.
    until(WANT + ' notifications', function () { return get('/notifications').json; },
      function (r) {
        if (!r) return false;
        var items = typeof TEXT === 'undefined' ? r.items : r.items.filter(function (n) { return JSON.stringify(n).indexOf(TEXT) >= 0; });
        return items.length === Number(WANT);
      });
    break;
  case 'bell-web-delete':
    // Deleted at the web's bell: the newest one whose words hold TEXT.
    var bl = get('/notifications').json;
    var hit = bl.items.filter(function (n) { return JSON.stringify(n).indexOf(TEXT) >= 0; });
    if (!hit.length) throw new Error('no notification with ' + TEXT + ': ' + JSON.stringify(bl));
    send('DELETE', '/notifications/' + hit[0].id);
    break;
  case 'unread-at-least':
    until('at least ' + WANT + ' unread notifications', function () { return get('/notifications').json; },
      function (r) { return r && r.unread >= Number(WANT); });
    break;
  case 'unread-none':
    until('no unread notifications', function () { return get('/notifications').json; },
      function (r) { return r && r.unread === 0; });
    break;

  // --- Talk (NAME: the chat; KIND: standard or encrypted) ---
  case 'talk-room':
    until('a ' + kindOf() + ' chat with ' + NAME, function () { return talkRoom(NAME, kindOf()); }, function (r) { return r !== null; });
    break;
  case 'talk-room-gone':
    until('no chat called ' + NAME, function () { return talkRoom(NAME, kindOf()); }, function (r) { return r === null; });
    break;
  case 'talk-messages-at-least':
    until('at least ' + WANT + ' messages in ' + NAME, function () { var r = talkRoom(NAME, kindOf()); return r ? r.lastSeq : -1; },
      function (n) { return n >= Number(WANT); });
    break;
  case 'talk-says':
    until(NAME + ' holds "' + TEXT + '"', function () { var r = talkRoom(NAME, 'standard'); return r ? talkMessages(r.id) : []; },
      function (ms) { return ms.some(function (m) { return m.payload && m.payload.text === TEXT; }); });
    break;
  case 'talk-reply-to':
    // A message TEXT that quotes another (its payload's reply).
    until(NAME + ' holds the reply "' + TEXT + '"', function () { var r = talkRoom(NAME, 'standard'); return r ? talkMessages(r.id) : []; },
      function (ms) { return ms.some(function (m) { return m.payload && m.payload.text === TEXT && m.payload.reply; }); });
    break;
  case 'talk-reaction':
    until(NAME + ' holds a reaction', function () { var r = talkRoom(NAME, 'standard'); return r ? talkMessages(r.id) : []; },
      function (ms) { return ms.some(function (m) { return m.payload && m.payload.emoji && m.payload.on !== false; }); });
    break;
  case 'talk-refers':
    // A message of another kind that refers to the one saying TEXT (an
    // edit of it, its deletion): WANT is how many such there must be.
    until(WANT + ' messages referring to "' + TEXT + '" in ' + NAME, function () {
      var r = talkRoom(NAME, 'standard'); if (!r) return -1;
      var ms = talkMessages(r.id);
      var first = ms.filter(function (m) { return m.payload && m.payload.text === TEXT && m.kind === 1; });
      if (!first.length) return -1;
      return ms.filter(function (m) { return m.ref === first[0].seq && !(m.payload && m.payload.emoji); }).length;
    }, function (n) { return n >= Number(WANT); });
    break;
  case 'talk-say':
    // The other person writes in the Standard chat with the app's account.
    var room = talkRoom(NAME, 'standard');
    if (!room) throw new Error('no Standard chat with ' + NAME);
    talkSay(room.id, Number(WANT), TEXT);
    break;
  case 'talk-say-sticker':
    // The other person sends a sticker of a pack, as Hearth's web writes
    // it (docs/talk-format.md, "A sticker from a pack"); TEXT its emoji's
    // stand-in name.
    var sroom = talkRoom(NAME, 'standard');
    if (!sroom) throw new Error('no Standard chat with ' + NAME);
    talkSay(sroom.id, Number(WANT), '', { v: 1, pic: { id: 0, key: '', mime: 'image/webp', w: 256, h: 256, name: TEXT }, sticker: { id: 1, set: 1 } });
    break;
  case 'talk-muted':
    until(NAME + ' muted ' + WANT, function () { return talkRoom(NAME, kindOf()); },
      function (r) { return r !== null && String(r.muted) === WANT; });
    break;
  case 'talk-favourite':
    until(NAME + ' pinned to the top ' + WANT, function () { return talkRoom(NAME, kindOf()); },
      function (r) { return r !== null && String(r.favourite) === WANT; });
    break;
  case 'talk-pins':
    until(WANT + ' pinned messages in ' + NAME, function () {
      var r = talkRoom(NAME, kindOf()); return r ? get('/talk/rooms/' + r.id + '/pins').json.pins.length : -1;
    }, function (n) { return String(n) === WANT; });
    break;
  case 'talk-scheduled':
    until(WANT + ' scheduled messages in ' + NAME, function () {
      var r = talkRoom(NAME, kindOf()); return r ? get('/talk/rooms/' + r.id + '/scheduled').json.scheduled.length : -1;
    }, function (n) { return String(n) === WANT; });
    break;
  case 'talk-members':
    until(WANT + ' members in ' + NAME, function () { return talkRoom(NAME, kindOf()); },
      function (r) { return r !== null && String(r.members) === WANT; });
    break;

  default:
    throw new Error('api.js: no check called ' + CHECK);
}
