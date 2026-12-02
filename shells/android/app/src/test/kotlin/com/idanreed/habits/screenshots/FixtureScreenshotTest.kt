package com.idanreed.habits.screenshots

import android.app.Application
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import com.github.takahirom.roborazzi.captureRoboImage
import com.idanreed.habits.FixtureJson
import com.idanreed.habits.shared.AboutVm
import com.idanreed.habits.shared.DialogVm
import com.idanreed.habits.shared.EditVm
import com.idanreed.habits.shared.IntroVm
import com.idanreed.habits.shared.ListVm
import com.idanreed.habits.shared.SettingsVm
import com.idanreed.habits.shared.SyncVm
import com.idanreed.habits.shared.ThemeVm
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.ui.AppContent
import com.idanreed.habits.ui.about.AboutScreen
import com.idanreed.habits.ui.common.LocalInlineDialogs
import com.idanreed.habits.ui.dialogs.DialogHost
import com.idanreed.habits.ui.edit.EditScreen
import com.idanreed.habits.ui.intro.IntroScreen
import com.idanreed.habits.ui.list.ListScreen
import com.idanreed.habits.ui.settings.SettingsScreen
import com.idanreed.habits.ui.theme.HabitsTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A plain application: the screenshots need no Rust core. */
class ScreenshotApp : Application()

/**
 * Renders every `fixtures/viewmodels/{app,list,edit,settings,dialog,intro,
 * about,sync}__*.json` through the real composables (PLAN §6, T2), plus the
 * dark and pure-black themes of a few screens. Goldens live in
 * `src/test/screenshots/`; `verifyRoborazziDebug` fails on any pixel diff.
 * The device matches upstream's screenshots: 1080×1920 at 420 dpi.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h731dp-420dpi", application = ScreenshotApp::class)
class FixtureScreenshotTest(private val case: String) {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun screenshot() {
        val (name, variant) = case.split("@").let { it[0] to it.getOrNull(1) }
        val theme = themeOf(variant)
        compose.setContent {
            CompositionLocalProvider(LocalInlineDialogs provides true) { RenderFixture(name, theme) }
        }
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("src/test/screenshots/${case.replace('@', '_')}.png")
    }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun cases(): List<Array<Any>> {
            // The sync status sits at the bottom of Settings: the sync__ fixtures
            // are rendered on a tall screen (TallFixtureScreenshotTest).
            val fixtures = FixtureJson.fixtures("app", "list", "edit", "settings", "dialog", "intro", "about")
            val themed =
                listOf(
                    "app__list@dark",
                    "app__list@pureblack",
                    "list__selection@dark",
                    "edit__existing_with_reminder@dark",
                    "settings__signed_in@dark",
                    "dialog__checkmark@dark",
                    "dialog__number@pureblack",
                )
            return (fixtures + themed + handBuiltDialogs.keys).map { arrayOf(it) }
        }
    }
}

@Composable
internal fun RenderFixture(name: String, theme: ThemeVm) {
    val none: (com.idanreed.habits.shared.Event) -> Unit = {}
    val prefix = name.substringBefore("__")
    if (prefix == "app") {
        val vm = FixtureJson.load<ViewModel>(name)
        AppContent(if (theme.dark) vm.copy(theme = theme) else vm, none, openUrl = {})
        return
    }
    HabitsTheme(theme) {
        Box(Modifier.fillMaxSize()) {
            when (prefix) {
                "list" -> ListScreen(FixtureJson.load<ListVm>(name), none)
                "edit" -> EditScreen(FixtureJson.load<EditVm>(name), none)
                "settings" -> SettingsScreen(FixtureJson.load<SettingsVm>(name), syncFor(name), none)
                "sync" -> {
                    val sync = FixtureJson.load<SyncVm>(name)
                    val settings = if (sync.signedIn) "settings__signed_in" else "settings__signed_out"
                    SettingsScreen(FixtureJson.load<SettingsVm>(settings), sync, none)
                }
                "dialog" -> {
                    // Dialogs over the list they open from.
                    ListScreen(FixtureJson.load<ListVm>("list__habits"), none)
                    DialogHost(handBuiltDialogs[name] ?: FixtureJson.load<DialogVm>(name), none)
                }
                "intro" -> IntroScreen(FixtureJson.load<IntroVm>(name), none)
                "about" -> AboutScreen(FixtureJson.load<AboutVm>(name), none, openUrl = {})
                else -> error("no renderer for $name")
            }
        }
    }
}

/**
 * Dialog states no core fixture covers, built from the core's strings: the
 * server URL dialog after a release build refused a plain-HTTP URL
 * (`settings.rs` server URL dialog, `strings::SERVER_URL_HTTPS_ONLY`).
 */
internal val handBuiltDialogs: Map<String, DialogVm> =
    mapOf(
        "dialog__server_url_error" to
            DialogVm.TextInput(
                title = "Sync server",
                text = "http://habits.example.com",
                hint = "https://tandem.svc.idanreed.com",
                error = "Must be an https:// URL",
                confirmLabel = "Save",
                cancelLabel = "Cancel",
            ),
    )

private fun syncFor(settings: String): SyncVm =
    FixtureJson.load(if (settings == "settings__signed_in") "sync__idle" else "sync__signed_out")

internal fun themeOf(variant: String?): ThemeVm =
    when (variant) {
        "dark" -> ThemeVm(dark = true, pureBlack = false)
        "pureblack" -> ThemeVm(dark = true, pureBlack = true)
        else -> ThemeVm(dark = false, pureBlack = false)
    }

/**
 * The settings screen is longer than a phone: these render it (and the sync
 * status cases) on a tall screen, so every row is in a golden.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h2600dp-420dpi", application = ScreenshotApp::class)
class TallFixtureScreenshotTest(private val case: String) {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun screenshot() {
        val (name, variant) = case.split("@").let { it[0] to it.getOrNull(1) }
        compose.setContent {
            CompositionLocalProvider(LocalInlineDialogs provides true) { RenderFixture(name, themeOf(variant)) }
        }
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("src/test/screenshots/${case.replace('@', '_')}__full.png")
    }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun cases(): List<Array<Any>> =
            (FixtureJson.fixtures("settings", "sync") + listOf("settings__signed_in@dark")).map { arrayOf(it) }
    }
}
