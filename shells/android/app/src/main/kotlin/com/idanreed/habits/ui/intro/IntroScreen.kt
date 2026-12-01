package com.idanreed.habits.ui.intro

import android.app.Activity
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.idanreed.habits.R
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.IntroEvent
import com.idanreed.habits.shared.IntroVm
import kotlin.math.absoluteValue
import kotlinx.coroutines.launch

/** Upstream `IntroActivity`'s slide colours and images, by page. */
private val pageColors = listOf(Color(0xFF194673), Color(0xFFFFA726), Color(0xFF9575CD))
private val pageImages = listOf(R.drawable.intro_icon_1, R.drawable.intro_icon_2, R.drawable.intro_icon_4)

/** AppIntro2's round bottom buttons and inactive page dots. */
private val ButtonBg = Color.Black.copy(alpha = 0.35f)
private val DotOff = Color.Black.copy(alpha = 0.35f)

/**
 * Upstream `IntroActivity` (AppIntro2, status bar hidden): full-colour
 * slides with the title near the top, a large image and the description;
 * round skip / next (done) buttons and page dots at the bottom.
 */
@Composable
fun IntroScreen(vm: IntroVm, onEvent: (Event) -> Unit, modifier: Modifier = Modifier) {
    HideStatusBar()
    val pager = rememberPagerState { vm.pages.size }
    val scope = rememberCoroutineScope()
    val done = { onEvent(Event.Intro(IntroEvent.DONE)) }
    val page = pager.currentPage
    val fraction = pager.currentPageOffsetFraction
    val next = (page + if (fraction > 0) 1 else -1).coerceIn(0, vm.pages.lastIndex.coerceAtLeast(0))
    val background = lerp(color(page), color(next), fraction.absoluteValue)
    BoxWithConstraints(modifier.fillMaxSize().background(background)) {
        val h = maxHeight
        val w = maxWidth
        HorizontalPager(pager, Modifier.fillMaxSize()) { i ->
            val p = vm.pages[i]
            Box(Modifier.fillMaxSize()) {
                // Centres measured on upstream's 411×914 dp slide: title at
                // 13%, an image 80% of the width at 43%, description at 79%.
                Text(
                    p.title,
                    color = Color.White,
                    fontSize = 28.sp,
                    fontWeight = FontWeight.Bold,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp).centerAt(h * 0.133f),
                )
                Image(
                    painterResource(pageImages[i % pageImages.size]),
                    null,
                    Modifier.align(Alignment.TopCenter).width(w * 0.8f).centerAt(h * 0.433f),
                )
                Text(
                    p.description,
                    color = Color.White,
                    fontSize = 16.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 32.dp).centerAt(h * 0.79f),
                )
            }
        }
        Row(
            Modifier.align(Alignment.BottomCenter)
                .fillMaxWidth()
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(start = 17.dp, end = 17.dp, bottom = 1.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val last = page == vm.pages.lastIndex
            // Skip ends the intro too (hidden on the last slide).
            RoundButton(
                if (last) null else R.drawable.ic_skip,
                vm.doneLabel,
                if (last) "intro-skip" else "intro-done",
                onClick = done,
            )
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.Center) {
                repeat(vm.pages.size) { i ->
                    Box(
                        Modifier.padding(horizontal = 4.dp)
                            .size(8.dp)
                            .background(if (i == page) Color.White else DotOff, CircleShape),
                    )
                }
            }
            if (last) {
                RoundButton(R.drawable.ic_done, vm.doneLabel, "intro-done", onClick = done)
            } else {
                RoundButton(R.drawable.ic_arrow_forward, vm.nextLabel, "intro-next") {
                    scope.launch { pager.animateScrollToPage(page + 1) }
                }
            }
        }
    }
}

/** Places this element so its vertical centre is at [y] from the top. */
private fun Modifier.centerAt(y: Dp): Modifier =
    layout { measurable, constraints ->
        val placeable = measurable.measure(constraints.copy(minHeight = 0))
        layout(placeable.width, placeable.height) {
            placeable.place(0, (y.roundToPx() - placeable.height / 2).coerceAtLeast(0))
        }
    }

/** AppIntro2's 56 dp round button; the skip one is hidden on the last slide. */
@Composable
private fun RoundButton(icon: Int?, description: String, tag: String, onClick: () -> Unit) {
    Box(
        Modifier.size(56.dp)
            .then(if (icon != null) Modifier.background(ButtonBg, CircleShape).clickable(onClick = onClick) else Modifier)
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) Icon(painterResource(icon), description, tint = Color.White, modifier = Modifier.size(24.dp))
    }
}

/** AppIntro's `showStatusBar(false)`, while the intro is on screen. */
@Composable
private fun HideStatusBar() {
    val view = LocalView.current
    DisposableEffect(view) {
        val window = (view.context as? Activity)?.window
        val controller = window?.let { WindowCompat.getInsetsController(it, view) }
        controller?.hide(WindowInsetsCompat.Type.statusBars())
        onDispose { controller?.show(WindowInsetsCompat.Type.statusBars()) }
    }
}

private fun color(page: Int) = pageColors[page.coerceAtLeast(0) % pageColors.size]
