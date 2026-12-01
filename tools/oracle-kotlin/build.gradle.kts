// Oracle harness: upstream uhabits-core (pinned, JVM target) + a JSON Lines CLI.
//
// Upstream sources are compiled straight from the pinned tree, taken from
// $UHABITS_SRC (or -PuhabitsSrc=...). The Nix build and `nix develop .#oracle`
// both point it at the `uhabits-upstream` flake input.
//
// Dependency versions mirror upstream gradle/libs.versions.toml @ 82c1ff28
// (Kotlin 2.3.20, kotlinx-coroutines 1.10.1, kotlin-inject 0.9.0, sqlite-jdbc
// 3.45.1.0). Upstream's guava/opencsv/commons-codec/jsr305/androidx.annotation
// are declared for jvmMain but never imported by its sources, so they are left out.
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("multiplatform") version "2.3.20"
}

val upstreamRoot: File = run {
    val path = providers.environmentVariable("UHABITS_SRC").orNull
        ?: providers.gradleProperty("uhabitsSrc").orNull
        ?: error("Set UHABITS_SRC (or -PuhabitsSrc) to the pinned upstream uhabits tree; `nix develop .#oracle` does this.")
    file(path)
}
val upstreamCore = upstreamRoot.resolve("uhabits-core")
check(upstreamCore.resolve("src/commonMain/kotlin").isDirectory) {
    "UHABITS_SRC=$upstreamRoot does not look like the uhabits repository"
}

repositories {
    mavenCentral()
}

kotlin {
    jvm {
        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_17)
            // Same flag as upstream uhabits-core/build.gradle.kts.
            freeCompilerArgs.add("-jvm-default=enable")
        }
    }

    compilerOptions {
        freeCompilerArgs.add("-Xexpect-actual-classes")
    }

    sourceSets {
        commonMain {
            kotlin.srcDir(upstreamCore.resolve("src/commonMain/kotlin"))
            dependencies {
                implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.1")
                compileOnly("me.tatarka.inject:kotlin-inject-runtime:0.9.0")
            }
        }
        jvmMain {
            kotlin.srcDir(upstreamCore.resolve("src/jvmMain/java"))
            // Ship the migrations inside the jar so the CLI does not depend on CWD
            // (upstream's JavaResourceFile resolves "assets/main/..." against CWD).
            resources.srcDir(upstreamCore.resolve("assets/main"))
            resources.include("migrations/**")
            dependencies {
                // Upstream only uses sqlite-jdbc in jvmTest; JavaDatabaseOpener needs it at runtime.
                implementation("org.xerial:sqlite-jdbc:3.45.1.0")
                // sqlite-jdbc logs through slf4j; bind it to nothing instead of a stderr warning.
                runtimeOnly("org.slf4j:slf4j-nop:1.7.36")
                implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
            }
        }
    }
}

tasks.withType<JavaCompile>().configureEach {
    options.release.set(17)
}

// Upstream files come from the read-only Nix store; copies must be writable.
tasks.withType<AbstractCopyTask>().configureEach {
    filePermissions { unix("rw-r--r--") }
    dirPermissions { unix("rwxr-xr-x") }
}

// build/harness/lib/*.jar: everything the CLI needs on its classpath.
val installHarness by tasks.registering(Sync::class) {
    group = "distribution"
    description = "Collects the harness jar and its runtime classpath into build/harness/lib."
    from(tasks.named("jvmJar"))
    from(configurations.named("jvmRuntimeClasspath"))
    into(layout.buildDirectory.dir("harness/lib"))
}

tasks.named("assemble") {
    dependsOn(installHarness)
}
