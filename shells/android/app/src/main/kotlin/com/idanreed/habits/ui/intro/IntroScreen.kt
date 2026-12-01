package com.idanreed.habits.ui.intro

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.IntroEvent
import com.idanreed.habits.shared.IntroVm
import kotlin.math.absoluteValue
import kotlinx.coroutines.launch

/** Upstream `IntroActivity`'s slide colours and images, by page. */
private val pageColors = listOf(Color(0xFF194673), Color(0xFFFFA726), Color(0xFF9575CD))
private val pageImages = listOf(R.drawable.intro_icon_1, R.drawable.intro_icon_2, R.drawable.intro_icon_4)

/**
 * Upstream `IntroActivity` (AppIntro2): full-colour slides with a title, an
 * image and a description; skip, page dots and next / done at the bottom.
 */
@Composable
fun IntroScreen(vm: IntroVm, onEvent: (Event) -> Unit, modifier: Modifier = Modifier) {
    val pager = rememberPagerState { vm.pages.size }
    val scope = rememberCoroutineScope()
    val done = { onEvent(Event.Intro(IntroEvent.DONE)) }
    val page = pager.currentPage
    val fraction = pager.currentPageOffsetFraction
    val next = (page + if (fraction > 0) 1 else -1).coerceIn(0, vm.pages.lastIndex.coerceAtLeast(0))
    val background = lerp(color(page), color(next), fraction.absoluteValue)
    Box(modifier.fillMaxSize().background(background)) {
        HorizontalPager(pager, Modifier.fillMaxSize()) { i ->
            val p = vm.pages[i]
            Column(
                Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 32.dp, vertical = 48.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.SpaceEvenly,
            ) {
                Text(p.title, color = Color.White, fontSize = 28.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
                Image(painterResource(pageImages[i % pageImages.size]), null, Modifier.size(180.dp))
                Text(p.description, color = Color.White, fontSize = 16.sp, textAlign = TextAlign.Center)
            }
        }
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().windowInsetsPadding(WindowInsets.safeDrawing).height(56.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val last = page == vm.pages.lastIndex
            Box(Modifier.size(56.dp), contentAlignment = Alignment.Center) {
                if (!last) {
                    // AppIntro2's skip button finishes the intro too.
                    Text(
                        "»",
                        color = Color.White,
                        fontSize = 28.sp,
                        modifier = Modifier.clickable(onClick = done).padding(12.dp).testTag("intro-done"),
                    )
                }
            }
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.Center) {
                repeat(vm.pages.size) { i ->
                    Box(
                        Modifier.padding(4.dp)
                            .size(8.dp)
                            .background(Color.White.copy(alpha = if (i == page) 1f else 0.5f), CircleShape),
                    )
                }
            }
            Box(Modifier.size(56.dp), contentAlignment = Alignment.Center) {
                if (last) {
                    Icon(
                        painterResource(R.drawable.ic_done),
                        contentDescription = vm.doneLabel,
                        tint = Color.White,
                        modifier = Modifier.clickable(onClick = done).padding(12.dp).testTag("intro-done"),
                    )
                } else {
                    Icon(
                        painterResource(R.drawable.ic_arrow_forward),
                        contentDescription = vm.nextLabel,
                        tint = Color.White,
                        modifier =
                            Modifier.clickable { scope.launch { pager.animateScrollToPage(page + 1) } }
                                .padding(12.dp)
                                .testTag("intro-next"),
                    )
                }
            }
        }
        Spacer(Modifier.height(0.dp))
    }
}

private fun color(page: Int) = pageColors[page.coerceAtLeast(0) % pageColors.size]
