-keep class com.xmahjong.helper.jni.** { *; }
-keep class com.xmahjong.helper.webview.** { *; }
# ONNX Runtime exchanges classes and fields directly with its native libraries.
-keep class ai.onnxruntime.** { *; }
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
