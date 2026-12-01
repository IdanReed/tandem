// The Glance home-screen widgets: providers, the habit picker, the widget
// data store and the action sink :app implements. docs/android-widgets.md.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.roborazzi)
}

val viewModelFixtures: File = rootDir.resolve("../../fixtures/viewmodels")

android {
    namespace = "com.idanreed.habits.widgets"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        minSdk = 28
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    sourceSets {
        named("test") { kotlin.directories += "../charts/src/testShared/kotlin" }
    }

    testOptions {
        // Like the app's: RemoteViewsCompat picks the in-memory collection
        // adapter (API 31+ behaviour) only for targetSdk >= 31.
        targetSdk = 37
        unitTests {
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
    outputDir.set(file("src/test/screenshots"))
}

dependencies {
    api(project(":shared"))
    implementation(project(":charts"))

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.glance.appwidget)
    implementation(libs.androidx.core.remoteviews)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)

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

    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.core)
}
