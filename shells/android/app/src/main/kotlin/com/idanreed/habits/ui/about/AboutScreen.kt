package com.idanreed.habits.ui.about

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.AboutVm
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.ui.common.Toolbar
import com.idanreed.habits.ui.theme.LocalHabitsColors

/** Upstream `AboutActivity` (`about.xml`): the app card and the links card. */
@Composable
fun AboutScreen(vm: AboutVm, onEvent: (Event) -> Unit, openUrl: (String) -> Unit, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    Column(modifier.fillMaxSize().background(colors.windowBg)) {
        Toolbar(
            title = vm.title,
            background = colors.toolbar(11),
            onBack = { onEvent(Event.App(AppEvent.Back)) },
            backTag = "about-back",
        )
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).windowInsetsPadding(WindowInsets.navigationBars)) {
            Card {
                Image(painterResource(R.drawable.intro_icon_1), null, Modifier.padding(6.dp).size(100.dp))
                Text(
                    vm.appName,
                    color = colors.accent,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(6.dp),
                )
                Text(vm.version, color = colors.text, fontSize = 14.sp, modifier = Modifier.testTag("about-version"))
            }
            Card {
                Text(
                    stringResource(R.string.links),
                    color = colors.accent,
                    fontSize = 16.sp,
                    modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp),
                )
                vm.links.forEachIndexed { i, link ->
                    Text(
                        link.label,
                        color = colors.text,
                        fontSize = 16.sp,
                        modifier =
                            Modifier.fillMaxWidth()
                                .clickable { openUrl(link.url) }
                                .padding(vertical = 12.dp)
                                .testTag("about-link:$i"),
                    )
                }
            }
        }
    }
}

/** Upstream `Card` style: 16 dp padding (4 dp right), 3 dp side margins, 1 dp elevation. */
@Composable
private fun Card(content: @Composable ColumnScope.() -> Unit) {
    val colors = LocalHabitsColors.current
    Column(
        Modifier.fillMaxWidth()
            .padding(start = 3.dp, end = 3.dp, bottom = 1.dp)
            .shadow(1.dp)
            .background(colors.cardBg)
            .padding(start = 16.dp, end = 4.dp, top = 16.dp, bottom = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        content = content,
    )
}
