package com.danvics.hearth.platform

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat

/**
 * The system's question whether the app may show notifications, put once
 * the person is signed in (Android 13 and later ask per app; before, the
 * app simply may). Without it nothing the apps announce is seen: an
 * upload going on, Hearth's notifications, a call ringing. Android itself
 * stops asking after a second No, so this only ever asks while the answer
 * is open. [ask] false: the lanes' test builds, whose flows the dialog
 * would cover.
 */
@Composable
fun NotificationsAsk(ask: Boolean) {
    if (!ask || Build.VERSION.SDK_INT < 33) return
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    LaunchedEffect(Unit) {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
}
