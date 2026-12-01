// Generated code only; produced by `nix run .#android-build`:
//   generated/kotlin   BoltFFI Kotlin bindings (CoreFfi, CruxShell) + JNI glue
//   generated/types    facet typegen (Event, ViewModel, Effect, Requests, bincode)
//   generated/jniLibs  libhabits_ffi.so for arm64-v8a and x86_64
plugins {
    alias(libs.plugins.android.library)
}

android {
    namespace = "com.idanreed.habits.shared"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    buildToolsVersion = "37.0.0"
    ndkVersion = "28.2.13676358"

    defaultConfig {
        minSdk = 28
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        named("main") {
            kotlin.directories += "../generated/kotlin"
            kotlin.directories += "../generated/types"
            jniLibs.directories += "../generated/jniLibs"
        }
    }
}
