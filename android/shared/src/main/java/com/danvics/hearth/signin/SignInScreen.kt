package com.danvics.hearth.signin

import com.danvics.hearth.ui.AppIconLayers
import com.danvics.hearth.ui.AppMark
import android.content.Context
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.ReportDrawn
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import com.danvics.hearth.core.Account
import com.danvics.hearth.shared.R
import com.danvics.hearth.platform.PasskeyPrompt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Sign-in: the server ([server], the one in use; another Hearth typed
 * there is checked and kept, then [onServerKept] starts the app again
 * over it), username or email and password, or a passkey, asked for by the
 * app or on the server's own page in the browser, whichever this server
 * and this device allow (PasskeyWays), or the organisation's sign-in on
 * that page; then the second factor the account has. Labels and controls only. [mark] is
 * the app's own mark over the form (Hearth's or Hearth Talk's).
 * [continueAs] is the name Hearth is signed in as on this device (Hearth
 * Talk's handoff, Handoff); its button runs [onContinue]. Hearth passes null.
 */
@Composable
fun SignInScreen(
    mark: AppIconLayers,
    model: SignInModel,
    passkeys: PasskeyPrompt,
    server: String,
    onServerKept: () -> Unit,
    continueAs: String?,
    onContinue: () -> Unit,
) {
    val ui by model.ui.collectAsState()
    val activity = checkNotNull(LocalActivity.current) { "sign-in is drawn in an activity" }
    val browser = remember(activity) { SystemBrowser(activity) }
    // What the server lets this app offer, asked once it is known.
    val offers by produceState(ServerCheck.Offers(signup = false, web = null), server) {
        value = withContext(Dispatchers.IO) { ServerCheck.offers(server) }
    }
    val native by produceState(false, server) {
        value = withContext(Dispatchers.IO) { AssetLinks.letsIn(activity.applicationContext, server) }
    }
    val ways = PasskeyWays(native, offers.web)
    // The browser came back from the server's page.
    val answer by SignInReturn.waiting.collectAsState()
    LaunchedEffect(answer) {
        answer?.let {
            SignInReturn.taken()
            // A toast: this screen is gone once signed in.
            val app = activity.applicationContext
            model.webAnswer(it) { who -> Toast.makeText(app, signedInAs(app, who), Toast.LENGTH_LONG).show() }
        }
    }
    ReportDrawn()
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(
            Modifier
                .fillMaxSize()
                .safeDrawingPadding()
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Column(Modifier.widthIn(max = 420.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                AppMark(mark, Modifier.align(Alignment.CenterHorizontally))
                val other = ui.otherDevice
                val email = ui.email
                when {
                    other != null -> OtherDeviceStep(ui, other, model)
                    ui.secondStep -> SecondStep(ui, model, passkeys, ways, browser)
                    email != null -> EmailCodeStep(ui, email, model)
                    else -> FirstStep(ui, model, passkeys, server, onServerKept, offers, ways, browser, continueAs, onContinue)
                }
            }
        }
    }
}

/** "Signed in as Ada (ada)": the name, and the username that tells two
 *  accounts of one name apart. */
private fun signedInAs(context: Context, who: Account): String =
    context.getString(R.string.signed_in_as, if (who.displayName.isEmpty() || who.displayName == who.username) who.username else "${who.displayName} (${who.username})")

@Composable
private fun FirstStep(
    ui: SignInUi,
    model: SignInModel,
    passkeys: PasskeyPrompt,
    server: String,
    onServerKept: () -> Unit,
    offers: ServerCheck.Offers,
    ways: PasskeyWays,
    browser: PageOpener,
    continueAs: String?,
    onContinue: () -> Unit,
) {
    var shown by rememberSaveable { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    // The keyboard goes when a step is sent, so the next screen is not under it.
    val submit = {
        focus.clearFocus()
        keyboard?.hide()
        // Sign-in to the first screen with content (Home's recent files).
        com.danvics.hearth.app.Timings.start(com.danvics.hearth.app.Timings.SIGN_IN)
        model.submitPassword()
    }
    Title(R.string.sign_in)
    // Hearth signed in here: its account is the first choice, the form below.
    if (continueAs != null) {
        Button(onClick = onContinue, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("continue-as")) {
            Text(stringResource(R.string.continue_as, continueAs))
        }
    }
    ServerField(current = server, onKept = onServerKept, enabled = !ui.busy)
    OutlinedTextField(
        shape = MaterialTheme.shapes.medium,
        value = ui.login, onValueChange = model::setLogin,
        label = { Text(stringResource(R.string.login)) }, singleLine = true, enabled = !ui.busy,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next, autoCorrectEnabled = false),
        modifier = Modifier.fillMaxWidth().testTag("login"),
    )
    OutlinedTextField(
        shape = MaterialTheme.shapes.medium,
        value = ui.password, onValueChange = model::setPassword,
        label = { Text(stringResource(R.string.password)) }, singleLine = true, enabled = !ui.busy,
        visualTransformation = if (shown) VisualTransformation.None else PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { submit() }),
        trailingIcon = {
            IconButton(onClick = { shown = !shown }) {
                Icon(
                    painterResource(if (shown) R.drawable.ic_eye_off else R.drawable.ic_eye),
                    stringResource(if (shown) R.string.hide_password else R.string.show_password),
                )
            }
        },
        modifier = Modifier.fillMaxWidth().testTag("password"),
    )
    Problem(ui.error)
    Button(onClick = submit, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("sign-in")) {
        Text(stringResource(R.string.sign_in))
    }
    if (ways.offered) {
        OutlinedButton(onClick = { model.passkeyAlone(passkeys, ways, browser) }, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("passkey")) {
            Icon(painterResource(R.drawable.ic_fingerprint), null)
            Text(stringResource(R.string.sign_in_passkey), Modifier.padding(start = 8.dp))
        }
    }
    // The organisation's sign-in, on the server's own page.
    offers.web?.sso?.let { name ->
        OutlinedButton(onClick = { model.webSignIn(browser) }, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("sso")) {
            Text(stringResource(R.string.sign_in_with, name))
        }
    }
    OutlinedButton(onClick = model::useEmail, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("email-code")) {
        Icon(painterResource(R.drawable.ic_app_mail), null)
        Text(stringResource(R.string.email_code), Modifier.padding(start = 8.dp))
    }
    // The server lets people create accounts: its web page does it.
    if (offers.signup) {
        val uri = LocalUriHandler.current
        TextButton(onClick = { uri.openUri(ServerCheck.createAccount(server)) }, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().testTag("signup")) {
            Text(stringResource(R.string.create_account))
        }
    }
}

/** The mailed code: the address, then the code from the mail (or its
 *  link, opened on this device, which signs in by itself). */
@Composable
private fun EmailCodeStep(ui: SignInUi, email: EmailStep, model: SignInModel) {
    BackHandler(onBack = model::start)
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val done = { focus.clearFocus(); keyboard?.hide() }
    Title(R.string.sign_in)
    OutlinedTextField(
        shape = MaterialTheme.shapes.medium,
        value = email.address, onValueChange = model::setAddress,
        label = { Text(stringResource(R.string.email)) }, singleLine = true, enabled = !ui.busy,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = if (email.sent) ImeAction.Next else ImeAction.Send, autoCorrectEnabled = false),
        keyboardActions = KeyboardActions(onSend = { done(); model.sendCode() }),
        modifier = Modifier.fillMaxWidth().testTag("address"),
    )
    if (!email.sent) {
        Problem(ui.error)
        Button(onClick = { done(); model.sendCode() }, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("send-code")) {
            Text(stringResource(R.string.send_code))
        }
    } else {
        OutlinedTextField(
        shape = MaterialTheme.shapes.medium,
            value = ui.code, onValueChange = model::setCode,
            label = { Text(stringResource(R.string.code)) }, singleLine = true, enabled = !ui.busy,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done, autoCorrectEnabled = false),
            keyboardActions = KeyboardActions(onDone = { done(); model.submitEmailCode() }),
            modifier = Modifier.fillMaxWidth().testTag("code"),
        )
        Problem(ui.error)
        Button(onClick = { done(); model.submitEmailCode() }, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("verify")) {
            Text(stringResource(R.string.sign_in))
        }
        TextButton(onClick = model::sendCode, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("send-again")) {
            Text(stringResource(R.string.send_again))
        }
    }
    TextButton(onClick = model::start, enabled = !ui.busy, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.back)) }
}

/** A mailed link started on another device: its code, to type there, or
 *  signing in here instead. */
@Composable
private fun OtherDeviceStep(ui: SignInUi, other: OtherDevice, model: SignInModel) {
    BackHandler(onBack = model::start)
    Title(R.string.other_device)
    Text(other.address, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
    Text(
        other.code, style = MaterialTheme.typography.displaySmall,
        modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("other-device-code"),
    )
    Problem(ui.error)
    Button(onClick = model::signInHere, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("sign-in-here")) {
        Text(stringResource(R.string.sign_in_here))
    }
    TextButton(onClick = model::start, enabled = !ui.busy, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.cancel)) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SecondStep(ui: SignInUi, model: SignInModel, passkeys: PasskeyPrompt, ways: PasskeyWays, browser: PageOpener) {
    BackHandler(onBack = model::back)
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val submit = { focus.clearFocus(); keyboard?.hide(); model.submitCode() }
    Title(R.string.second_factor)
    if (ui.factors.size > 1) {
        // Chips, not segmented buttons: they wrap when the text is large.
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ui.factors.forEach { f ->
                FilterChip(
                    selected = ui.factor == f, onClick = { model.choose(f) },
                    label = { Text(stringResource(f.label)) },
                    modifier = Modifier.testTag("factor:${f.wire}"),
                )
            }
        }
    }
    if (ui.factor == Factor.Passkey) {
        Problem(ui.error)
        Button(onClick = { model.secondFactorPasskey(passkeys, ways, browser) }, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("use-passkey")) {
            Icon(painterResource(R.drawable.ic_fingerprint), null)
            Text(stringResource(R.string.use_passkey), Modifier.padding(start = 8.dp))
        }
    } else {
        val backup = ui.factor == Factor.BackupCode
        OutlinedTextField(
        shape = MaterialTheme.shapes.medium,
            value = ui.code, onValueChange = model::setCode,
            label = { Text(stringResource(if (backup) R.string.factor_backup else R.string.code)) }, singleLine = true, enabled = !ui.busy,
            keyboardOptions = KeyboardOptions(
                keyboardType = if (backup) KeyboardType.Ascii else KeyboardType.NumberPassword,
                imeAction = ImeAction.Done, autoCorrectEnabled = false,
            ),
            keyboardActions = KeyboardActions(onDone = { submit() }),
            modifier = Modifier.fillMaxWidth().testTag("code"),
        )
        Problem(ui.error)
        Button(onClick = submit, enabled = !ui.busy, modifier = Modifier.fillMaxWidth().height(52.dp).testTag("verify")) {
            Text(stringResource(R.string.verify))
        }
    }
    TextButton(onClick = model::back, enabled = !ui.busy, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.back)) }
}

private val Factor.label: Int
    get() = when (this) {
        Factor.Totp -> R.string.factor_totp
        Factor.BackupCode -> R.string.factor_backup
        Factor.Passkey -> R.string.factor_passkey
    }

@Composable
private fun Title(text: Int) {
    Text(stringResource(text), style = MaterialTheme.typography.headlineLarge, modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 12.dp))
}

/** A failed step's words, under the fields. */
@Composable
private fun Problem(e: SignInError?) {
    val text = when (e) {
        null -> return
        is SignInError.Hearth -> e.message
        SignInError.Offline -> stringResource(R.string.error_offline)
        SignInError.PasskeyUnavailable -> stringResource(R.string.error_passkey)
        SignInError.NoBrowser -> stringResource(R.string.error_no_browser)
    }
    Text(text, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("error"))
}
