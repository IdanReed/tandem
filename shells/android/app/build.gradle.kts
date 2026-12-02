import com.android.build.api.variant.HasDeviceTests
import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.roborazzi)
}

// Shared test inputs, outside the Android project.
val repoRoot: File = rootDir.resolve("../..")
val viewModelFixtures: File = repoRoot.resolve("fixtures/viewmodels")
val upstreamLoopDb: File = repoRoot.resolve("fixtures/upstream/loop.db")

// Release signing (docs/android.md "Releases"). The keystore and its
// passwords live outside the repo, in a properties file with storeFile,
// storePassword, keyAlias and keyPassword: $TANDEM_RELEASE_PROPERTIES, else
// ~/.config/habits-clone/release.properties. Without it, packaging a release
// fails (checkReleaseSigning); it never falls back to the debug key. Debug
// builds don't read it.
val releasePropertiesFile: File =
    providers.environmentVariable("TANDEM_RELEASE_PROPERTIES").orNull?.takeIf { it.isNotBlank() }?.let(::File)
        ?: File(System.getProperty("user.home"), ".config/habits-clone/release.properties")
val releaseSigningKeys = listOf("storeFile", "storePassword", "keyAlias", "keyPassword")
val releaseSigning: Properties? =
    releasePropertiesFile.takeIf { it.isFile }?.let { file ->
        Properties().apply { file.inputStream().use(::load) }
    }
val releaseStoreFile: File? =
    releaseSigning?.getProperty("storeFile")?.takeIf { it.isNotBlank() }?.let { path ->
        // A relative storeFile is relative to the properties file.
        File(path).let { if (it.isAbsolute) it else releasePropertiesFile.parentFile.resolve(path) }
    }
val releaseSigningProblem: String? =
    when {
        releaseSigning == null ->
            "no release signing properties at $releasePropertiesFile " +
                "(set TANDEM_RELEASE_PROPERTIES, or create it: docs/android.md \"Releases\")"
        releaseSigningKeys.any { releaseSigning.getProperty(it).isNullOrBlank() } ->
            "$releasePropertiesFile must set " +
                releaseSigningKeys.filter { releaseSigning.getProperty(it).isNullOrBlank() }.joinToString()
        releaseStoreFile?.isFile != true -> "the release keystore $releaseStoreFile does not exist"
        else -> null
    }

android {
    // The Kotlin package (and R class) keep the working name; the installed
    // app is applicationId's (PLAN §1: Tandem).
    namespace = "com.idanreed.habits"
    // Compose 1.13 requires 37.1+; the Nix SDK carries platform android-37.2.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    // Both pinned to what the Nix SDK carries (it is read-only, so AGP
    // can't download its own defaults).
    buildToolsVersion = "37.0.0"
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.idanreed.tandem"
        minSdk = 28
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        // The ABIs libhabits_ffi.so is built for (crates/ffi/boltffi.toml).
        // Without this a dependency's 32-bit .so's (androidx graphics-path)
        // would let a 32-bit device install an app that can't load the core.
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // AppAuth's redirect receiver (PLAN §1: custom-scheme redirect).
        manifestPlaceholders["appAuthRedirectScheme"] = "com.idanreed.tandem"
    }

    signingConfigs {
        create("release") {
            if (releaseSigningProblem == null && releaseSigning != null) {
                storeFile = releaseStoreFile
                storePassword = releaseSigning.getProperty("storePassword")
                keyAlias = releaseSigning.getProperty("keyAlias")
                keyPassword = releaseSigning.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            // R8 stays off for now: the BoltFFI JNI bindings and the
            // generated types would need keep rules first.
            isMinifyEnabled = false
            if (releaseSigningProblem == null) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1,LICENSE*,NOTICE*}"
        }
    }

    testOptions {
        unitTests {
            // Robolectric renders Compose with the app's resources (fonts,
            // drawables, strings).
            isIncludeAndroidResources = true
            all { test ->
                test.systemProperty("habits.fixtures", viewModelFixtures.absolutePath)
                test.inputs.dir(viewModelFixtures)
                test.maxHeapSize = "3g"
            }
        }
    }
}

roborazzi {
    // Goldens are committed; `nix run .#android-screenshots -- record`
    // rewrites them, `verifyRoborazziDebug` (T2) compares.
    outputDir.set(file("src/test/screenshots"))
}

/** Copies the upstream Loop backup into the instrumented tests' assets. */
abstract class FixtureAssets : DefaultTask() {
    @get:InputFile
    abstract val loopDb: RegularFileProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @TaskAction
    fun copy() {
        val out = outputDir.get().asFile
        out.mkdirs()
        loopDb.get().asFile.copyTo(out.resolve("loop.db"), overwrite = true)
    }
}

val fixtureAssets =
    tasks.register<FixtureAssets>("fixtureAssets") {
        loopDb.set(upstreamLoopDb)
        outputDir.set(layout.buildDirectory.dir("generated/fixtureAssets"))
    }

// Packaging a release APK or bundle needs the release key (see the top of
// this file). Only packaging depends on it, so release compiles, lint and
// unit tests still run without the keystore.
val checkReleaseSigning =
    tasks.register("checkReleaseSigning") {
        description = "Fails unless the release signing properties and keystore are present."
        val problem = releaseSigningProblem
        doLast {
            if (problem != null) throw GradleException("Release signing: $problem")
        }
    }
tasks
    .matching { it.name in setOf("packageRelease", "packageReleaseBundle", "signReleaseBundle") }
    .configureEach { dependsOn(checkReleaseSigning) }

androidComponents {
    onVariants { variant ->
        (variant as? HasDeviceTests)?.deviceTests?.values?.forEach { deviceTest ->
            deviceTest.sources.assets?.addGeneratedSourceDirectory(fixtureAssets, FixtureAssets::outputDir)
        }
    }
}

dependencies {
    implementation(project(":shared"))
    implementation(project(":charts"))
    implementation(project(":widgets"))

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.process)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.work.runtime)
    implementation(libs.appauth)
    implementation(libs.okhttp)
    implementation(libs.konfetti.compose)
    implementation(libs.androidx.documentfile)
    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)

    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.roborazzi.junit.rule)
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.androidx.test.ext.junit)
    testImplementation(libs.kotlinx.serialization.json)
    testImplementation(libs.kotlin.reflect)

    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.rules)
    androidTestImplementation(libs.androidx.test.espresso.core)
    androidTestImplementation(libs.androidx.test.espresso.intents)
    androidTestImplementation(libs.androidx.test.uiautomator)
    androidTestImplementation(libs.androidx.work.testing)
    androidTestImplementation(libs.okhttp)
}
