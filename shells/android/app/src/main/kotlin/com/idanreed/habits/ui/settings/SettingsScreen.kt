package com.idanreed.habits.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.SettingItemVm
import com.idanreed.habits.shared.SettingKey
import com.idanreed.habits.shared.SettingKind
import com.idanreed.habits.shared.SettingsEvent
import com.idanreed.habits.shared.SettingsVm
import com.idanreed.habits.shared.SyncStateVm
import com.idanreed.habits.shared.SyncVm
import com.idanreed.habits.ui.common.CompatSwitch
import com.idanreed.habits.ui.common.Toolbar
import com.idanreed.habits.ui.theme.GravityCenterVertically
import com.idanreed.habits.ui.theme.HabitsColors
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.Material
import com.idanreed.habits.ui.theme.wholePx

/** Upstream `SettingsActivity`: palette colour 11 toolbar. */
private const val SETTINGS_TOOLBAR_COLOR = 11

/**
 * Upstream `SettingsFragment` (`preferences.xml`) plus the account and sync
 * section. Every row sends `SettingsEvent::Tapped { key }`; the core flips
 * switches and opens the choice dialogs.
 */
@Composable
fun SettingsScreen(vm: SettingsVm, sync: SyncVm, onEvent: (Event) -> Unit, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    Column(modifier.fillMaxSize().background(colors.contrast0)) {
        Toolbar(
            title = vm.title,
            background = colors.toolbar(SETTINGS_TOOLBAR_COLOR),
            onBack = { onEvent(Event.App(AppEvent.Back)) },
            backTag = "settings-back",
        )
        LazyColumn(Modifier.weight(1f).testTag("settings-list"), contentPadding = WindowInsets.navigationBars.asPaddingValues()) {
            for (section in vm.sections) {
                item(key = "section:${section.title}") {
                    Text(
                        section.title,
                        color = colors.accent,
                        // preference_category_custom.xml sets no style: regular weight.
                        fontSize = 14.sp.wholePx,
                        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp),
                    )
                }
                if (section.items.any { it.key == SettingKey.SIGNIN || it.key == SettingKey.SIGNOUT }) {
                    item(key = "sync-status") { SyncStatus(sync) }
                }
                for (item in section.items) {
                    item(key = "setting:${item.key.name}") {
                        SettingRow(item) { onEvent(Event.Settings(SettingsEvent.Tapped(item.key))) }
                    }
                }
            }
        }
    }
}

/** MDC `textColorSecondary`: 60% black, or 70% white in the dark themes. */
private val HabitsColors.secondaryText: Color get() = if (dark) Color(0xB3FFFFFF) else Color(0x99000000)

/**
 * AndroidX `preference_material.xml`: 16 dp in from either side, the title
 * and the summary straight under it in a block with 16 dp above and below,
 * then the widget frame (16 dp, then the 48 dp switch), centred.
 */
@Composable
private fun SettingRow(item: SettingItemVm, onClick: () -> Unit) {
    val colors = LocalHabitsColors.current
    Row(
        Modifier.fillMaxWidth()
            .clickable(enabled = item.enabled, onClick = onClick)
            .alpha(if (item.enabled) 1f else 0.38f)
            .padding(horizontal = 16.dp)
            .testTag("setting:${item.key.name}"),
        verticalAlignment = GravityCenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(vertical = 16.dp)) {
            Text(item.title, color = colors.text, fontSize = 16.sp.wholePx)
            if (item.summary.isNotEmpty()) {
                Text(item.summary, color = colors.secondaryText, fontSize = 14.sp.wholePx)
            }
        }
        val kind = item.kind
        if (kind is SettingKind.Toggle) {
            Spacer(Modifier.width(16.dp))
            CompatSwitch(
                checked = kind.checked,
                onChange = onClick,
                enabled = item.enabled,
                modifier = Modifier.testTag("switch:${item.key.name}"),
            )
        }
    }
}

/**
 * The sync status (beyond upstream): state icon and label, the account,
 * changes waiting, and the last error.
 */
@Composable
fun SyncStatus(sync: SyncVm, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    val (icon, tint) =
        when (sync.state) {
            SyncStateVm.LOADING -> R.drawable.ic_sync to colors.contrast60
            SyncStateVm.SIGNEDOUT -> R.drawable.ic_account to colors.contrast60
            SyncStateVm.IDLE -> R.drawable.ic_cloud_done to colors.accent
            SyncStateVm.SYNCING -> R.drawable.ic_sync to colors.accent
            SyncStateVm.OFFLINE -> R.drawable.ic_cloud_off to colors.contrast60
            SyncStateVm.ERROR -> R.drawable.ic_error to Material.errorRed
        }
    Row(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp).testTag("sync-status"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), contentDescription = sync.state.name, tint = tint, modifier = Modifier.size(24.dp))
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(sync.label, color = colors.text, fontSize = 16.sp.wholePx, modifier = Modifier.testTag("sync-label"))
            sync.account?.let { Text(it, color = colors.secondaryText, fontSize = 14.sp.wholePx) }
            sync.pendingLabel?.let {
                Text(
                    it,
                    color = colors.secondaryText,
                    fontSize = 14.sp.wholePx,
                    modifier = Modifier.testTag("sync-pending"),
                )
            }
            sync.error?.let {
                // Offline is a notice; only a failed round is shown as an error.
                val color = if (sync.state == SyncStateVm.ERROR) Material.errorRed else colors.secondaryText
                Text(it, color = color, fontSize = 14.sp.wholePx, modifier = Modifier.testTag("sync-error"))
            }
        }
    }
}
