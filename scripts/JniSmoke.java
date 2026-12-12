import com.xmahjong.helper.jni.MahjongCore;

/** Runs the real Kotlin JNI declarations against the host build of xmahjong_core. */
public final class JniSmoke {
    private static final MahjongCore core = MahjongCore.INSTANCE;

    private static void require(boolean ok) {
        if (!ok) throw new AssertionError();
    }

    public static void main(String[] args) {
        long a = core.nativeCreateSession();
        long b = core.nativeCreateSession();
        try {
            require(a > 0 && b > 0 && a != b);
            core.nativeSetPrismReady(a, true);
            core.nativeFeedFrame(a, 1, 1, new byte[0]);
            require(core.nativeGetHudJson(a).contains("\"frames_seen\":1"));
            require(core.nativeGetHudJson(b).contains("\"frames_seen\":0"));
            require(core.nativeTakePrismEvents(a).isEmpty());
            require(core.nativeSubmitPrismCandidates(a, "[]", false).contains("\"bot_forced\":false"));
            core.nativeReset(a);
            require(core.nativeGetHudJson(a).contains("\"frames_seen\":0"));
            core.nativeDestroySession(a);
            require(core.nativeGetHudJson(a).equals("{}"));
            require(!core.nativeGetHudJson(b).equals("{}"));
            System.out.println("JNI checks passed for core " + core.nativeGetVersion());
        } finally {
            core.nativeDestroySession(a);
            core.nativeDestroySession(b);
        }
    }
}
