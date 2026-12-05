-keep class com.xmahjong.helper.jni.** { *; }
-keep class com.xmahjong.helper.webview.** { *; }
-keep class com.xmahjong.helper.model.** { *; }
-keep class ai.onnxruntime.** { *; }

# kotlinx.serialization keep rules (safe if R8 minification is enabled later)
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class com.xmahjong.helper.**$$serializer { *; }
-keepclassmembers class com.xmahjong.helper.** {
    *** Companion;
}
-keepclasseswithmembers class com.xmahjong.helper.** {
    kotlinx.serialization.KSerializer serializer(...);
}

-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
