-keep class com.akagi.android.jni.** { *; }
-keep class com.akagi.android.webview.** { *; }
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
