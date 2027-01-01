package android.net;

/** As Network.java: what LiveKit's Room.kt uses of it. */
public class ConnectivityManager {
    public static class NetworkCallback {
        public void onAvailable(Network network) {
        }

        public void onLost(Network network) {
        }
    }
}
