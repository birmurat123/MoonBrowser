# Strip source filenames from release DEX bytecode
-renamesourcefileattribute SourceFile

# Preserve Gson models & Vault JSON field names
-keep class com.moonbrowser.android.model.** { *; }
-keepattributes Signature, *Annotation*

# Preserve JavascriptInterface methods
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# BouncyCastle Argon2id
-dontwarn org.bouncycastle.**
-keep class org.bouncycastle.crypto.generators.Argon2BytesGenerator { *; }
-keep class org.bouncycastle.crypto.params.Argon2Parameters** { *; }
