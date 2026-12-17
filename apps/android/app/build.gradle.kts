plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Single version source: the repo-root VERSION file (see scripts/bump-version.mjs).
// versionCode is derived so it always grows: 0.2.3 -> 203, 1.4.12 -> 10412.
val orivonVersion: String = rootProject.file("../../VERSION").readText().trim()
val orivonVersionCode: Int = orivonVersion.split(".").map { it.toInt() }.let { (major, minor, patch) ->
    major * 10_000 + minor * 100 + patch
}

// Release signing comes from environment variables (set by CI from GitHub secrets).
// Without them, release builds fall back to the local debug key so local builds keep working.
val releaseKeystorePath: String? = System.getenv("ORIVON_ANDROID_KEYSTORE")?.takeIf { it.isNotBlank() }

android {
    namespace = "com.orivon.remote"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.orivon.remote"
        minSdk = 26
        targetSdk = 35
        versionCode = orivonVersionCode
        versionName = orivonVersion
    }

    signingConfigs {
        if (releaseKeystorePath != null) {
            create("release") {
                storeFile = file(releaseKeystorePath)
                storePassword = System.getenv("ORIVON_ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("ORIVON_ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("ORIVON_ANDROID_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = if (releaseKeystorePath != null) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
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
        buildConfig = true
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.webkit:webkit:1.12.1")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation(platform("androidx.compose:compose-bom:2024.10.01"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
}
