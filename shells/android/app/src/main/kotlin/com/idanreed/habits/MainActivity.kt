package com.idanreed.habits

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color as AndroidColor
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.HapticFeedbackConstants
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.idanreed.habits.core.UiRequest
import com.idanreed.habits.notify.NotifyEffects
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.ImportEvent
import com.idanreed.habits.shared.NotificationEvent
import com.idanreed.habits.ui.AppContent
import com.idanreed.habits.ui.common.AlertFrame
import com.idanreed.habits.ui.common.DialogButton
import com.idanreed.habits.ui.common.HabitsDialog
import com.idanreed.habits.ui.common.dialogSecondaryText
import com.idanreed.habits.ui.theme.HabitsColors
import java.io.File
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import nl.dionsegijn.konfetti.compose.KonfettiView
import nl.dionsegijn.konfetti.core.Party
import nl.dionsegijn.konfetti.core.Position
import nl.dionsegijn.konfetti.core.emitter.Emitter

/**
 * The single activity. It renders the core's view model and performs the
 * effects that need an activity: the file picker, the browser sign-in,
 * snackbars, confetti, haptics, the share sheet and links. Notification
 * buttons that open the app arrive here as intents.
 */
class MainActivity : ComponentActivity() {
    private val app get() = application as HabitsApp

    private val pickFile =
        registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> onFilePicked(uri) }

    private val signIn =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            app.effects.auth.onAuthorizationResult(result.resultCode, result.data)
        }

    /** Upstream `SettingsFragment`'s `ACTION_OPEN_DOCUMENT_TREE` for the public backup folder. */
    private val pickFolder =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            app.effects.platform.onFolderPicked(result.data?.data.takeIf { result.resultCode == RESULT_OK })
        }

    private val notificationPermission =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    private var askedForNotifications = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
        )
        setContent { Main() }
        if (savedInstanceState == null) handleIntent(intent)
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.RESUMED) {
                // Upstream ListHabitsActivity.onResume: ask for notifications once
                // there is a reminder to show (API 33+).
                app.effects.notify.scheduled.collect { alarms -> if (alarms.isNotEmpty()) askForNotifications() }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    /** Notification buttons that open the app (no trampoline, deviation views-3). */
    private fun handleIntent(intent: Intent?) {
        val habit = intent?.getStringExtra(NotifyEffects.EXTRA_HABIT) ?: return
        val date = intent.getIntExtra(NotifyEffects.EXTRA_DATE, 0)
        val event =
            when (intent.action) {
                ACTION_OPEN_HABIT -> NotificationEvent.Opened(habit)
                ACTION_ENTER -> NotificationEvent.Enter(habit, date)
                ACTION_SNOOZE -> NotificationEvent.Snooze(habit)
                else -> return
            }
        app.core.update(Event.Notification(event))
    }

    private fun askForNotifications() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || askedForNotifications) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {
            return
        }
        askedForNotifications = true
        notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
    }

    /** SAF "open document": copy it somewhere the Rust core can read, then `FilePicked`. */
    private fun onFilePicked(uri: Uri?) {
        lifecycleScope.launch {
            val path =
                uri?.let {
                    withContext(Dispatchers.IO) {
                        runCatching {
                            val file = File(cacheDir, "import-${System.currentTimeMillis()}")
                            contentResolver.openInputStream(it)!!.use { input -> file.outputStream().use { out -> input.copyTo(out) } }
                            file.absolutePath
                        }.getOrNull()
                    }
                }
            app.core.update(Event.ImportData(ImportEvent.FilePicked(path)))
        }
    }

    @Composable
    private fun Main() {
        val core = app.core
        val vm by core.view.collectAsStateWithLifecycle()
        val snackbar = remember { SnackbarHostState() }
        val scope = rememberCoroutineScope()
        val view = LocalView.current
        val lifecycleOwner = LocalLifecycleOwner.current
        var parties by remember { mutableStateOf<List<Party>>(emptyList()) }
        var exactAlarmPrompt by remember { mutableStateOf(false) }
        val notFound = stringResource(R.string.activity_not_found)
        val colors = HabitsColors.of(vm.theme)

        BackHandler(enabled = !vm.backExitsApp) { core.update(Event.App(AppEvent.Back)) }

        LaunchedEffect(lifecycleOwner) {
            lifecycleOwner.repeatOnLifecycle(Lifecycle.State.STARTED) {
                app.ui.requests.collect { request ->
                    when (request) {
                        is UiRequest.PickFile -> pickFile.launch(request.mimeTypes.toTypedArray())
                        is UiRequest.PickFolder ->
                            try {
                                pickFolder.launch(
                                    Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                                        .addFlags(
                                            Intent.FLAG_GRANT_READ_URI_PERMISSION or
                                                Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                                                Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
                                        )
                                        .apply {
                                            request.initial?.let {
                                                putExtra(android.provider.DocumentsContract.EXTRA_INITIAL_URI, it)
                                            }
                                        },
                                )
                            } catch (e: ActivityNotFoundException) {
                                app.effects.platform.onFolderPicked(null)
                                scope.launch { snackbar.showSnackbar(notFound) }
                            }
                        is UiRequest.SignIn ->
                            try {
                                signIn.launch(request.intent)
                            } catch (e: ActivityNotFoundException) {
                                app.effects.auth.onAuthorizationUnavailable("no browser: ${e.message}")
                            }
                        is UiRequest.Message -> scope.launch { snackbar.showSnackbar(request.text) }
                        is UiRequest.Confetti ->
                            if (android.os.SystemClock.uptimeMillis() - request.at < 2_000) {
                                parties = listOf(confetti(colors.palette(request.color).toArgb(), request.x, request.y))
                            }
                        is UiRequest.Haptic ->
                            if (android.os.SystemClock.uptimeMillis() - request.at < 2_000) {
                                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            }
                        is UiRequest.Start ->
                            try {
                                startActivity(request.intent)
                            } catch (e: ActivityNotFoundException) {
                                scope.launch { snackbar.showSnackbar(notFound) }
                            }
                        UiRequest.ExactAlarmPermission -> exactAlarmPrompt = true
                    }
                }
            }
        }

        // Test tags double as resource ids for UI Automator (the T5 parity harness).
        Box(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }) {
            AppContent(vm, core::update, openUrl = { url ->
                app.ui.send(UiRequest.Start(Intent(Intent.ACTION_VIEW, Uri.parse(url))))
            })
            if (parties.isNotEmpty()) KonfettiView(Modifier.fillMaxSize(), parties = parties)
            SnackbarHost(
                snackbar,
                Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.navigationBars),
            ) { data ->
                // Upstream showMessage: a snackbar with white text.
                Snackbar(containerColor = Color(0xFF323232)) { Text(data.visuals.message, color = Color.White) }
            }
            if (exactAlarmPrompt) ExactAlarmPrompt(colors) { exactAlarmPrompt = false }
        }
    }

    /** API 31-32 without "Alarms & reminders": explain, then open the system screen. */
    @Composable
    private fun ExactAlarmPrompt(colors: HabitsColors, close: () -> Unit) {
        com.idanreed.habits.ui.theme.HabitsTheme(com.idanreed.habits.shared.ThemeVm(colors.dark, false)) {
            HabitsDialog(onDismissRequest = close) {
                AlertFrame(
                    stringResource(R.string.exact_alarm_title),
                    buttons =
                        listOf(
                            DialogButton(stringResource(R.string.cancel), "exact-cancel", close),
                            DialogButton(stringResource(R.string.open_settings), "exact-open") {
                                close()
                                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                                    runCatching {
                                        startActivity(
                                            Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:$packageName")),
                                        )
                                    }
                                }
                            },
                        ),
                ) {
                    Text(
                        stringResource(R.string.exact_alarm_message),
                        color = colors.dialogSecondaryText,
                        fontSize = 16.sp,
                        modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp),
                    )
                }
            }
        }
    }

    companion object {
        const val ACTION_OPEN_HABIT = "com.idanreed.habits.OPEN_HABIT"
        const val ACTION_ENTER = "com.idanreed.habits.ENTER_VALUE"
        const val ACTION_SNOOZE = "com.idanreed.habits.SNOOZE"

        /** Upstream `ListHabitsScreen.showConfetti`'s party, around [color]. */
        fun confetti(color: Int, x: Float, y: Float): Party =
            Party(
                speed = 0f,
                maxSpeed = 16f,
                damping = 0.9f,
                spread = 360,
                angle = 0,
                colors = listOf(changeHue(color, 180f), changeHue(color, 20f), changeHue(color, -20f), color),
                position = Position.Absolute(x, y),
                emitter = Emitter(duration = 25, TimeUnit.MILLISECONDS).max(25),
                timeToLive = 0,
            )

        /** Upstream `ColorUtils.changeHue`. */
        fun changeHue(color: Int, delta: Float): Int {
            val hsv = FloatArray(3)
            AndroidColor.colorToHSV(color, hsv)
            hsv[0] = (hsv[0] + delta).mod(360f)
            return AndroidColor.HSVToColor(hsv)
        }
    }
}
