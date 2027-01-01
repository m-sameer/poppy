plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.poppy"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.poppy"
        minSdk = 26
        targetSdk = 35
        versionCode = 6
        versionName = "0.4.1"

        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildFeatures {
        compose = true
    }

    androidResources {
        noCompress += listOf("db", "fst", "rfst", "hfstol", "onnx", "ttf")
    }

    // F-Droid reproducibility requirement: omit encrypted Google dependency metadata block
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }

    signingConfigs {
        val ksPath = System.getenv("POPPY_KEYSTORE_PATH")
        if (!ksPath.isNullOrBlank()) {
            create("release") {
                storeFile = file(ksPath)
                storePassword = System.getenv("POPPY_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("POPPY_KEY_ALIAS")
                keyPassword = System.getenv("POPPY_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfigs.findByName("release")?.let { signingConfig = it }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
        unitTests.all { test ->
            val nativeDir = file("src/test/resources/native").absolutePath
            val packsDir = rootProject.projectDir.parentFile.parentFile.resolve("packs").absolutePath
            test.systemProperty("jna.library.path", nativeDir)
            test.systemProperty("poppy.packs.dir", packsDir)
        }
    }
}

// The app carries the packs it was built with. Copied on every build: the engine refuses packs
// of another version, and a copy left from an earlier build would be unpacked over a newer one.
val bundlePacks by tasks.registering(Sync::class) {
    from(rootProject.projectDir.parentFile.parentFile.resolve("packs")) {
        include("*.pack/**")
    }
    into(layout.projectDirectory.dir("src/main/assets/packs"))
    includeEmptyDirs = false
}
tasks.named("preBuild") { dependsOn(bundlePacks) }

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)

    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    // Phase 5.1: pin Material3 >= 1.3 for predictive-back-capable ModalBottomSheet
    // (BOM 2024.10.01 maps material3 to 1.3.0; 1.3.1 carries the sheet fixes).
    implementation("androidx.compose.material3:material3:1.3.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.22.0")
    implementation("com.google.mlkit:translate:17.0.3")
    implementation("com.google.mediapipe:tasks-genai:0.10.35")

    implementation("net.java.dev.jna:jna:5.17.0@aar")

    debugImplementation("androidx.compose.ui:ui-tooling")

    testImplementation("junit:junit:4.13.2")
    testImplementation("net.java.dev.jna:jna:5.17.0")
}
