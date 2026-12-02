package com.idanreed.habits.ui.intro

import android.app.Activity
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.idanreed.habits.R
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.IntroEvent
import com.idanreed.habits.shared.IntroVm
import com.idanreed.habits.ui.common.truncated
import com.idanreed.habits.ui.theme.GravityCenter
import com.idanreed.habits.ui.theme.TextGravityCenter
import com.idanreed.habits.ui.theme.wholePx
import kotlin.math.absoluteValue
import kotlinx.coroutines.launch

/** Upstream `IntroActivity`'s slide colours and images, by page. */
private val pageColors = listOf(Color(0xFF194673), Color(0xFFFFA726), Color(0xFF9575CD))
private val pageImages = listOf(R.drawable.intro_icon_1, R.drawable.intro_icon_2, R.drawable.intro_icon_4)

/** AppIntro2's round buttons (`#59000000`) and its unselected page dots (`#22000000`). */
private val ButtonBg = Color(0x59000000)
private val DotOff = Color(0x22000000)

/** `appintro2_bottombar_height`: the bar the buttons and dots sit in. */
private val BottomBar = 90.dp

/**
 * Upstream `IntroActivity` (AppIntro2, status bar hidden): full-colour
 * slides with the title, a large image and the description; round skip /
 * next (done) buttons and page dots at the bottom. Laid out as AppIntro
 * 6.3's `appintro_fragment_intro.xml` and `appintro_intro_layout2.xml` (T5 D5).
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
    // AppIntro draws under the navigation bar (fitsSystemWindows=false).
    Box(modifier.fillMaxSize().background(background)) {
        HorizontalPager(pager, Modifier.fillMaxSize()) { i ->
            val p = vm.pages[i]
            // A 24 dp status-bar pad and the bottom bar's 90 dp, then the title,
            // image and description chained at weights 2:5:3.
            Column(Modifier.fillMaxSize().padding(top = 24.dp, bottom = BottomBar)) {
                // AppIntroDefaultHeading: 28 sp bold, 8 dp padding, centred
                // (autosize shrinks only text that doesn't fit).
                Box(Modifier.weight(2f).fillMaxWidth().padding(8.dp), contentAlignment = TextGravityCenter) {
                    Text(p.title, color = Color.White, fontSize = 28.sp.wholePx, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
                }
                // AppIntroDefaultImage: 32 dp side padding, centerInside. Upstream's
                // images are mdpi drawables, so one pixel is one dp; ours are
                // nodpi bitmaps sized here the same way, shrunk to fit.
                Box(Modifier.weight(5f).fillMaxWidth().padding(horizontal = 32.dp), contentAlignment = Alignment.Center) {
                    val image = painterResource(pageImages[i % pageImages.size])
                    val (w, h) = image.intrinsicSize.let { it.width to it.height }
                    Image(
                        image,
                        null,
                        Modifier.widthIn(max = w.dp).heightIn(max = h.dp).aspectRatio(w / h),
                        contentScale = ContentScale.Fit,
                    )
                }
                // AppIntroDefaultText: 16 sp, 16 dp padding, centred.
                Box(Modifier.weight(3f).fillMaxWidth().padding(16.dp), contentAlignment = GravityCenter) {
                    Text(p.description, color = Color.White, fontSize = 16.sp.wholePx, textAlign = TextAlign.Center)
                }
            }
        }
        Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(BottomBar)) {
            val last = page == vm.pages.lastIndex
            // Skip ends the intro too; AppIntro2 hides it on the last slide.
            RoundButton(
                if (last) null else R.drawable.ic_skip,
                vm.doneLabel,
                if (last) "intro-skip" else "intro-done",
                Modifier.align(Alignment.TopStart),
                onClick = done,
            )
            // The indicator container: 12 dp margins, centred; each dot is a 10 dp
            // oval inset 3 dp (truncated) on every side.
            Row(Modifier.align(GravityCenter).padding(12.dp)) {
                repeat(vm.pages.size) { i ->
                    Box(
                        Modifier.padding(3.dp.truncated)
                            .size(10.dp)
                            .background(if (i == page) Color.White else DotOff, CircleShape),
                    )
                }
            }
            if (last) {
                RoundButton(R.drawable.ic_done, vm.doneLabel, "intro-done", Modifier.align(Alignment.TopEnd), onClick = done)
            } else {
                RoundButton(R.drawable.ic_arrow_forward, vm.nextLabel, "intro-next", Modifier.align(Alignment.TopEnd)) {
                    scope.launch { pager.animateScrollToPage(page + 1) }
                }
            }
        }
    }
}

/**
 * `AppIntro2ButtonStyleCompat`: an 88 dp button with a 1 dp margin, its
 * 56 dp round background and 24 dp icon centred; the skip one is hidden on
 * the last slide.
 */
@Composable
private fun RoundButton(icon: Int?, description: String, tag: String, modifier: Modifier, onClick: () -> Unit) {
    Box(
        modifier.padding(1.dp).size(88.dp).then(if (icon != null) Modifier.clickable(onClick = onClick) else Modifier).testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) {
            Box(Modifier.size(56.dp).background(ButtonBg, CircleShape), contentAlignment = Alignment.Center) {
                Icon(painterResource(icon), description, tint = Color.White, modifier = Modifier.size(24.dp))
            }
        }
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
