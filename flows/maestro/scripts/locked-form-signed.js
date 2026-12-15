// What the web reads from the locked form after the flow (the stand-in's
// check, GET /standin/pdf): the value typed in the app, and the signature
// put into the form's own signature field (sign_field), not drawn on the
// page. STANDIN is the stand-in's address as the runner reaches it.
const answer = http.get(STANDIN + '/standin/pdf?path=/Documents/Locked%20form.pdf')
const web = json(answer.body)
if (JSON.stringify(web.fields.name) !== JSON.stringify(['Ada'])) {
  throw new Error('the typed value did not reach Hearth: ' + answer.body)
}
const signed = web.signed || []
if (signed.length !== 1 || signed[0].field !== 'signature' || signed[0].certificate !== 'none') {
  throw new Error('the signature did not go into the signature field: ' + answer.body)
}
output.lockedForm = 'signed in its field'
