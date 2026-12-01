// JVM-only build of the pinned upstream uhabits-core sources (commonMain + jvmMain),
// plus the oracle CLI. Upstream's own Gradle project is never built: it includes
// the Android module. See docs/oracle.md.
pluginManagement {
    repositories {
        mavenCentral()
        gradlePluginPortal()
    }
}

rootProject.name = "oracle-kotlin"
