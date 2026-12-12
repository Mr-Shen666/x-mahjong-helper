-keep class com.xmahjong.helper.jni.** { *; }
-keep class com.xmahjong.helper.webview.** { *; }
# ONNX Runtime exchanges classes and fields directly with its native libraries.
-keep class ai.onnxruntime.** { *; }
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# Tensor and action enum names are part of the ONNX and HUD protocols.
-keep enum com.epsilon.prism.input.InputSchema$Tensor { *; }
-keep enum com.epsilon.core.Action$Type { *; }
