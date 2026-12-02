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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.AboutVm
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.LinkVm
import com.idanreed.habits.ui.common.Toolbar
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.wholePx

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
                    fontSize = 16.sp.wholePx,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(6.dp),
                )
                Text(vm.version, color = colors.text, fontSize = 14.sp.wholePx, modifier = Modifier.testTag("about-version"))
            }
            Card {
                CardHeader(vm.linksTitle)
                vm.links.forEachIndexed { i, link -> LinkItem(link, "about-link:$i", openUrl) }
            }
            Card {
                CardHeader(vm.developersTitle)
                for (name in vm.developers) Item(name)
                LinkItem(vm.contributors, "about-contributors", openUrl)
            }
            Card {
                CardHeader(vm.translatorsTitle)
                for (group in vm.translators) {
                    // About.Item.Language: bold, small, on contrast20; About.Item's 6 dp above and below.
                    Text(
                        group.language,
                        color = colors.text,
                        fontSize = 14.sp.wholePx,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.fillMaxWidth().background(colors.contrast20).padding(vertical = 6.dp),
                    )
                    for (name in group.names) Item(name)
                }
            }
        }
    }
}

/** `CardHeader` in the about screen's colour. */
@Composable
private fun CardHeader(text: String) {
    Text(
        text,
        color = LocalHabitsColors.current.accent,
        fontSize = 16.sp.wholePx,
        modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp),
    )
}

/** `About.Item`: 16 sp, 6 dp above and below. */
@Composable
private fun Item(text: String) {
    Text(
        text,
        color = LocalHabitsColors.current.text,
        fontSize = 16.sp.wholePx,
        modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp),
    )
}

/** `About.Item.Clickable`: 12 dp above and below. */
@Composable
private fun LinkItem(link: LinkVm, tag: String, openUrl: (String) -> Unit) {
    Text(
        link.label,
        color = LocalHabitsColors.current.text,
        fontSize = 16.sp.wholePx,
        modifier =
            Modifier.fillMaxWidth()
                .clickable { openUrl(link.url) }
                .padding(vertical = 12.dp)
                .testTag(tag),
    )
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
