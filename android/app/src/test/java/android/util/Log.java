package android.util;

/**
 * Android's log for the JVM tests, whose android.jar throws at every call:
 * a model that only notes a refusal (FilesModel.openPath, a folder that is
 * not there) then failed on its log line instead, on a thread of its own,
 * and the error came up in whichever coroutine test ran next.
 */
public final class Log {
    private Log() {}

    public static int d(String tag, String msg) { return say(tag, msg, null); }
    public static int d(String tag, String msg, Throwable t) { return say(tag, msg, t); }
    public static int i(String tag, String msg) { return say(tag, msg, null); }
    public static int i(String tag, String msg, Throwable t) { return say(tag, msg, t); }
    public static int w(String tag, String msg) { return say(tag, msg, null); }
    public static int w(String tag, String msg, Throwable t) { return say(tag, msg, t); }
    public static int e(String tag, String msg) { return say(tag, msg, null); }
    public static int e(String tag, String msg, Throwable t) { return say(tag, msg, t); }

    /** One line in the test's own output. */
    private static int say(String tag, String msg, Throwable t) {
        System.out.println(tag + ": " + msg + (t == null ? "" : ": " + t));
        return 0;
    }
}
