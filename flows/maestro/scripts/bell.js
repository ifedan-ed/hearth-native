// The bell's checks and the web's part in its flows (synced-bell-*.yaml),
// through the stand-in's own controls: STANDIN is its address as the
// runner reaches it, STEP what to do.
//   reset            the stand-in back to its start (Hearth's three)
//   web-delete       the person deletes ID at the web's bell
//   web-add          a notification arrives, with SUBJECT
//   network-down/up  Hearth unreachable for the app, or back
//   hearth-has       Hearth's own list must be IDS ("4,1"; "" for none)
function post(path, body) {
  const answer = http.post(STANDIN + path, { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
  if (answer.status < 200 || answer.status > 299) throw new Error(path + ': ' + answer.status)
}

function ids() {
  return json(http.get(STANDIN + '/standin/bell').body).items.map(function (n) { return n.id }).join(',')
}

if (STEP === 'reset') post('/standin/reset', {})
else if (STEP === 'web-delete') post('/standin/bell/web', { delete: Number(ID) })
else if (STEP === 'web-add') post('/standin/bell/web', { add: SUBJECT })
else if (STEP === 'network-down') post('/standin/network', { up: false })
else if (STEP === 'network-up') post('/standin/network', { up: true })
else if (STEP === 'hearth-has') {
  // What the app did is sent just after it shows: asked again for a
  // moment before it counts as missing.
  let got = ids()
  for (let i = 0; i < 400 && got !== IDS; i++) got = ids()
  if (got !== IDS) throw new Error('Hearth has ' + got + ', not ' + IDS)
  output.bell = got
} else throw new Error('unknown STEP ' + STEP)
