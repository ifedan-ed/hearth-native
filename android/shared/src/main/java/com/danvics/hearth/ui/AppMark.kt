package com.danvics.hearth.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** An app's launcher icon as its two adaptive layers (Hearth's, Hearth
 *  Talk's): what [AppMark] draws. */
class AppIconLayers(@DrawableRes val background: Int, @DrawableRes val foreground: Int)

/**
 * The app's icon as the launcher draws it, over sign-in and the Server
 * screen (the first screens of Google's own apps show theirs): the
 * adaptive icon's two layers, cropped to their visible middle (an
 * adaptive layer is 108 units, 72 of them shown) in a rounded square.
 * The monochrome layer tinted in the accent read as a letter, not the app.
 */
@Composable
fun AppMark(icon: AppIconLayers, modifier: Modifier = Modifier, size: Dp = 80.dp) {
    Box(modifier.size(size).clip(RoundedCornerShape(size * 0.25f)), contentAlignment = Alignment.Center) {
        val layer = Modifier.requiredSize(size * 1.5f)
        Image(painterResource(icon.background), null, layer)
        Image(painterResource(icon.foreground), null, layer)
    }
}
