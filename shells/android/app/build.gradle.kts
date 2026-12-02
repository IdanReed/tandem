import com.android.build.api.variant.HasDeviceTests

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.roborazzi)
}

// Shared test inputs, outside the Android project.
val repoRoot: File = rootDir.resolve("../..")
val viewModelFixtures: File = repoRoot.resolve("fixtures/viewmodels")
val upstreamLoopDb: File = repoRoot.resolve("fixtures/upstream/loop.db")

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

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // AppAuth's redirect receiver (PLAN §1: custom-scheme redirect).
        manifestPlaceholders["appAuthRedirectScheme"] = "com.idanreed.tandem"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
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
