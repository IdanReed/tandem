pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "habits"

// :shared = generated code only (BoltFFI bindings, facet types, the .so's);
// :app = the Compose shell.
include(":app", ":shared")

// :charts = the habit screen's cards and charts; :widgets = the Glance
// home-screen widgets. Both only render core view models
// (docs/android-widgets.md).
include(":charts", ":widgets")
