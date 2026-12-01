// The habit screen (`ShowHabitScreen`), its cards and charts, and the history
// editor. Renders core view models only; docs/android-widgets.md.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.roborazzi)
}

// Shared test inputs, outside the Android project.
val viewModelFixtures: File = rootDir.resolve("../../fixtures/viewmodels")

android {
    namespace = "com.idanreed.habits.charts"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        minSdk = 28
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    sourceSets {
        // The fixture decoder, shared with :widgets' tests.
        named("test") { kotlin.directories += "src/testShared/kotlin" }
    }

    testOptions {
        unitTests {
            // Robolectric needs the merged resources (the FontAwesome font).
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
    // Committed goldens. Plain `testDebugUnitTest` verifies them (see
    // src/testShared/.../Screenshots.kt); `-Proborazzi.test.record=true`
    // rewrites them.
    outputDir.set(file("src/test/screenshots"))
}

dependencies {
    api(project(":shared"))

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.ui.tooling.preview)
    debugImplementation(libs.androidx.compose.ui.tooling)

    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.roborazzi.junit.rule)
    testImplementation(libs.kotlin.reflect)
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.androidx.test.core)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}
