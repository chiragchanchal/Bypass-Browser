// Bypass Browser Android App Module
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT)

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val bypassVersionName: String =
    (project.findProperty("bypassVersionName") as? String)?.takeIf { it.isNotBlank() } ?: "2.0.0"
val bypassVersionCode: Int =
    (project.findProperty("bypassVersionCode") as? String)?.toIntOrNull() ?: 20000

val releaseStorePath: String? = System.getenv("ANDROID_KEYSTORE_PATH")?.takeIf { it.isNotBlank() }
val releaseStorePass: String? = System.getenv("ANDROID_STORE_PASSWORD")?.takeIf { it.isNotBlank() }
val releaseKeyAlias: String? = System.getenv("ANDROID_KEY_ALIAS")?.takeIf { it.isNotBlank() }
val releaseKeyPass: String? = System.getenv("ANDROID_KEY_PASSWORD")?.takeIf { it.isNotBlank() }

android {
    namespace = "com.chiragchanchal.bypassbrowser"
    compileSdk = 34

    defaultConfig {
        applicationId = "com.chiragchanchal.bypassbrowser"
        minSdk = 26
        targetSdk = 34
        versionCode = bypassVersionCode
        versionName = bypassVersionName

        buildConfigField("String", "APP_AUTHOR", "\"Chirag Chanchal\"")
        buildConfigField("String", "APP_EMAIL", "\"chiragchanchal2345@gmail.com\"")
        buildConfigField("String", "APP_LICENSE", "\"MIT License\"")
        buildConfigField("String", "REPO_URL", "\"https://github.com/chiragchanchal/Bypass-Browser\"")
    }

    signingConfigs {
        if (releaseStorePath != null && releaseStorePass != null &&
            releaseKeyAlias != null && releaseKeyPass != null &&
            file(releaseStorePath).exists()
        ) {
            create("releaseSigning") {
                storeFile = file(releaseStorePath)
                storePassword = releaseStorePass
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPass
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
            signingConfig = signingConfigs.findByName("releaseSigning")
                ?: signingConfigs.getByName("debug")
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
        buildConfig = true
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.webkit:webkit:1.11.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
