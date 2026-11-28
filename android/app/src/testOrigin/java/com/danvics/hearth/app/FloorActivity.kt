package com.danvics.hearth.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.ReportDrawn
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text

/**
 * The test builds' floor for the cold start budget: an activity of this
 * process that draws one Material 3 text and nothing else, with no core.
 * The emulator lane launches it as it launches the app; the difference
 * between the two is what the app itself costs on that device.
 */
class FloorActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                Surface {
                    Text("Hearth")
                    ReportDrawn()
                }
            }
        }
    }
}
