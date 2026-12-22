# Strip source filenames from release DEX bytecode
-renamesourcefileattribute SourceFile

# Preserve generic signatures (e.g. List<SavedTab>) and annotations used by Gson
-keepattributes Signature,InnerClasses,EnclosingMethod,*Annotation*

# Preserve Gson models & Vault JSON field names
-keep class com.moonbrowser.android.model.** { *; }

# Session autosave / crash recovery (read and written with Gson)
-keep class com.moonbrowser.android.storage.SessionAutosaveData { *; }
-keep class com.moonbrowser.android.storage.CrashRecoveryPrompt { *; }

# Local Wi-Fi sync payloads (read and written with Gson)
-keep class com.moonbrowser.android.storage.SyncBookmarkDto { *; }
-keep class com.moonbrowser.android.storage.SyncTabDto { *; }
-keep class com.moonbrowser.android.storage.SyncBundleDto { *; }
-keep class com.moonbrowser.android.storage.SyncRequestEnvelopeDto { *; }
-keep class com.moonbrowser.android.storage.SyncResponseEnvelopeDto { *; }
-keep class com.moonbrowser.android.storage.PairedSyncPeer { *; }
-keep class com.moonbrowser.android.storage.SyncBeaconDto { *; }
-keep class com.moonbrowser.android.storage.SyncPeerStoreData { *; }

# Keep Gson generic type tokens intact
-keep class com.google.gson.reflect.TypeToken { *; }
-keep class * extends com.google.gson.reflect.TypeToken

# Preserve JavascriptInterface methods
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# BouncyCastle Argon2id
-dontwarn org.bouncycastle.**
-keep class org.bouncycastle.crypto.generators.Argon2BytesGenerator { *; }
-keep class org.bouncycastle.crypto.params.Argon2Parameters** { *; }

# Keep Wave 3 Gson-serialized profile & userscript metadata
-keep class com.moonbrowser.android.storage.BrowserProfile { *; }
-keep class com.moonbrowser.android.storage.ProfileRegistryState { *; }
-keep class com.moonbrowser.android.web.UserscriptMeta { *; }
