package com.idanreed.habits

import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.idanreed.habits.auth.AuthEffects
import com.idanreed.habits.shared.SyncStateVm
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Sign-in and sync against a local dev-oidc + habits-server (PLAN §4,
 * docs/dev-oidc.md): Authorization Code + PKCE through AppAuth, the token
 * exchange, the session in the Keystore, then a habit created here reaches
 * the server. `nix run .#android-test-e2e` starts the backend, forwards its
 * ports with `adb reverse`, passes `devOidcIssuer` and `syncServer`, and
 * afterwards checks the server holds the habit.
 *
 * The issuer is dev-oidc's, set through the debug build's "Sign-in server"
 * setting. The browser leg runs in [com.idanreed.habits.e2e.TestBrowserActivity]
 * (the test APK's browser, picked through the debug build's test browser):
 * dev-oidc answers the authorize request for `login_hint=alice` with an
 * immediate redirect, which the test browser hands to AppAuth's redirect
 * receiver, as a browser would.
 */
@RunWith(AndroidJUnit4::class)
class SignInSyncTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val args = InstrumentationRegistry.getArguments()
    private val issuer: String? = args.getString("devOidcIssuer")
    private val server: String? = args.getString("syncServer")
    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun launch() {
        assumeTrue("needs devOidcIssuer and syncServer (nix run .#android-test-e2e)", issuer != null && server != null)
        resetApp()
        app.effects.auth.testBrowser =
            AuthEffects.TestBrowser(
                loginHint = "alice",
                browserPackage = InstrumentationRegistry.getInstrumentation().context.packageName,
            )
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.passIntro()
    }

    @After
    fun close() {
        scenario?.close()
        if (issuer != null) app.effects.auth.testBrowser = null
    }

    @Test
    fun signsInCreatesAHabitAndSyncsIt() {
        compose.tap("overflow")
        compose.tap("menu:settings")
        // The sync server: the dev server through `adb reverse`.
        compose.tapSetting("SERVERURL")
        compose.type("text-input", server!!)
        compose.tap("dialog-confirm")
        compose.awaitCondition { vm.settings!!.sections.flatMap { it.items }.any { it.summary == server } }
        // The sign-in server: dev-oidc (a debug build's setting).
        compose.tapSetting("AUTHSERVER")
        compose.type("auth-issuer", issuer!!)
        compose.tap("dialog-confirm")
        compose.awaitCondition {
            vm.settings!!.sections.flatMap { it.items }.any { it.key.name == "AUTHSERVER" && it.summary == issuer }
        }

        compose.tapSetting("SIGNIN")
        compose.awaitTag("setting:SIGNOUT", timeout = 30_000)
        // The username comes from the ID token's preferred_username.
        assertEquals("alice", vm.sync.account)
        compose.tap("settings-back")

        compose.createHabit("Synced from Android")
        // The edit syncs after the 2 s debounce: nothing pending, no error.
        compose.awaitCondition(timeout = 30_000) {
            vm.sync.signedIn && vm.sync.pending == 0u && vm.sync.state == SyncStateVm.IDLE && vm.sync.error == null &&
                vm.sync.label.startsWith("Last synced")
        }
    }
}
