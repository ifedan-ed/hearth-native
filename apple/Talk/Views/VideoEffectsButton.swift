// Opens the system's panel of video effects (Portrait, which blurs the
// background, and Studio Light), beside one's own picture in a call.
// Shown only where the camera can carry them (CallStage.effects).

import HearthKit
import SwiftUI

struct VideoEffectsButton: View {
    var body: some View {
        Button(action: CameraEffects.show) {
            HearthIcon(name: "ic_video_effects", size: 24).frame(width: 44, height: 44)
        }
        .buttonStyle(.plain)
        .glass(Circle())
        .accessibilityLabel("Video effects")
        .accessibilityIdentifier("call.effects")
    }
}
