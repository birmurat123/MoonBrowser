plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.moonbrowser.android"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.moonbrowser.android"
        minSdk = 33
        targetSdk = 35
        versionCode = 35
        versionName = "1.1.33"
        resourceConfigurations += listOf("en", "tr", "es", "ja", "zh-rCN", "hi", "de", "fr", "pt", "ru", "ko", "it")

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        create("release") {
            // Release signing uses a local, untracked keystore plus passwords supplied
            // through Gradle properties (-PMOON_STORE_PASS=...) or environment variables.
            // Without them the release build stays unsigned.
            val ks = rootProject.file("moonbrowser-release.jks")
            val storePass = (project.findProperty("MOON_STORE_PASS") as String?) ?: System.getenv("MOON_STORE_PASS")
            val keyPass = (project.findProperty("MOON_KEY_PASS") as String?) ?: System.getenv("MOON_KEY_PASS")
            if (ks.exists() && !storePass.isNullOrEmpty() && !keyPass.isNullOrEmpty()) {
                storeFile = ks
                storePassword = storePass
                keyAlias = (project.findProperty("MOON_KEY_ALIAS") as String?) ?: System.getenv("MOON_KEY_ALIAS") ?: "moonbrowser"
                keyPassword = keyPass
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
            // Gradle fails on a signing config with no keystore, so attach it only when one is set.
            signingConfig = signingConfigs.getByName("release").takeIf { it.storeFile != null }
        }
        debug {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
    }

    packaging {
        resources {
            excludes += listOf(
                "/META-INF/{AL2.0,LGPL2.1}",
                "/META-INF/versions/9/OSGI-INF/MANIFEST.MF",
                "/META-INF/*.version",
                "/META-INF/CHANGES",
                "/META-INF/README.md",
                "DebugProbesKt.bin",
                "kotlin-tooling-metadata.json",
                "org/bouncycastle/pqc/**",
                "org/bouncycastle/x509/**"
            )
        }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")

    // BiometricPrompt + WebView Multi-Profile / SafeBrowsing helpers
    implementation("androidx.biometric:biometric:1.1.0")
    implementation("androidx.webkit:webkit:1.12.1")

    // Networking & Async
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")

    // Well-established crypto (Argon2id via BouncyCastle; AES-256-GCM via Android javax.crypto)
    implementation("org.bouncycastle:bcprov-jdk18on:1.87")
    implementation("com.google.code.gson:gson:2.11.0")
    // Pure Java QR decoder for local Wi-Fi QR pairing (zero native libs, R8-shrunk)
    implementation("com.google.zxing:core:3.5.3")

    testImplementation("junit:junit:4.13.2")
}
