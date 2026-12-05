-keep class com.xmahjong.helper.jni.** { *; }
-keep class com.xmahjong.helper.webview.** { *; }
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
