package com.danvics.hearth.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId

/**
 * An activity's content with every test tag below it also readable as a
 * resource id: the tools that drive the installed app from outside it
 * (the live walk's Maestro flows, flows/maestro/live; the speed lane's
 * uiautomator) find a control by the same name the app's own UI tests
 * use. Nothing is drawn and nothing is said differently to a person: a
 * resource id is not spoken by TalkBack. A dialog or a sheet is a window
 * of its own and is found by its words.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun ToolIds(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }) { content() }
}
