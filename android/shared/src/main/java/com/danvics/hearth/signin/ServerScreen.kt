package com.danvics.hearth.signin

import com.danvics.hearth.ui.AppIconLayers
import com.danvics.hearth.ui.AppMark
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.danvics.hearth.shared.R
import com.danvics.hearth.ui.HearthTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The first screen of an app with no server yet (Maintainer, 2026-11-30: "No
 * address in Hearth, empty. Let me and they input."): the Server field,
 * empty, and Continue. The address is checked to be a Hearth before it is
 * kept; [onKept] then makes the activity again over it, and sign-in's
 * Server field offers it (the last one used).
 */
@Composable
fun ServerScreen(mark: AppIconLayers, onKept: () -> Unit) {
    HearthTheme(primary = "") {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Column(
                Modifier.fillMaxSize().safeDrawingPadding().imePadding()
                    .verticalScroll(rememberScrollState()).padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Column(Modifier.widthIn(max = 420.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    AppMark(mark, Modifier.align(Alignment.CenterHorizontally))
                    ServerField(current = null, onKept = onKept, enabled = true, withContinue = true)
                }
            }
        }
    }
}

/**
 * The Server field, shared by the first screen and sign-in: [current]
 * (the server in use, null on the first screen) shown without https://.
 * What is typed is checked when the field is left, Next or Continue is
 * pressed: no web address, an address where nothing answers and one
 * that is not a Hearth are each refused in place; another Hearth is kept
 * ([ServerChoice]) and [onKept] starts the app again over it.
 */
@Composable
internal fun ServerField(current: String?, onKept: () -> Unit, enabled: Boolean, withContinue: Boolean = false) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var text by rememberSaveable(current) { mutableStateOf(current?.let(ServerAddress::shown).orEmpty()) }
    var problem by rememberSaveable { mutableStateOf<Int?>(null) }
    var checking by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    val use: () -> Unit = use@{
        val origin = ServerAddress.origin(text)
        if (origin == null) {
            problem = R.string.not_an_address
            return@use
        }
        text = ServerAddress.shown(origin)
        if (origin == current || checking) return@use
        checking = true
        scope.launch {
            val answer = withContext(Dispatchers.IO) { ServerCheck.check(origin) }
            checking = false
            problem = when (answer) {
                ServerCheck.Answer.HEARTH -> null
                ServerCheck.Answer.NOT_HEARTH -> R.string.not_a_hearth
                ServerCheck.Answer.UNREACHABLE -> R.string.server_unreachable
            }
            if (answer == ServerCheck.Answer.HEARTH) {
                ServerChoice.choose(context, origin)
                onKept()
            }
        }
    }
    OutlinedTextField(
        shape = MaterialTheme.shapes.medium,
        value = text, onValueChange = { text = it; problem = null },
        label = { Text(stringResource(R.string.server)) }, singleLine = true, enabled = enabled && !checking,
        placeholder = { Text("hearth.example.org") },
        isError = problem != null,
        supportingText = problem?.let { p -> { Text(stringResource(p)) } },
        keyboardOptions = KeyboardOptions(
            keyboardType = KeyboardType.Uri,
            imeAction = if (withContinue) ImeAction.Go else ImeAction.Next,
            autoCorrectEnabled = false,
        ),
        keyboardActions = KeyboardActions(
            onNext = {
                // Keep Android's normal move to the account field when
                // the server is already checked. Leaving normalises it.
                if (current != null && ServerAddress.origin(text) == current) {
                    defaultKeyboardAction(ImeAction.Next)
                } else {
                    use()
                }
            },
            onGo = { use() },
        ),
        modifier = Modifier.fillMaxWidth().testTag("server").onFocusChanged {
            if (!withContinue && focused && !it.isFocused) use()
            focused = it.isFocused
        },
    )
    if (withContinue) {
        Button(
            onClick = use, enabled = enabled && !checking && text.isNotBlank(),
            modifier = Modifier.fillMaxWidth().height(52.dp).testTag("server-continue"),
        ) { Text(stringResource(R.string.continue_)) }
    }
}
