package com.idanreed.habits.charts

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.click
import androidx.compose.ui.test.filterToOne
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import com.idanreed.habits.charts.draw.DpCanvas
import com.idanreed.habits.charts.draw.HistoryChartDrawer
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.DetailEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.HistoryEditorViewModel
import com.idanreed.habits.shared.ShowHabitViewModel
import com.idanreed.habits.shared.ShowMenuAction
import com.idanreed.habits.testing.Fixtures
import androidx.compose.ui.geometry.Offset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Every interaction becomes the core event the contract names; nothing else happens. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h1720dp-420dpi")
class ShowHabitEventsTest {
    @get:Rule val compose = createComposeRule()

    private val events = mutableListOf<Event>()

    private fun showYesNoDaily() {
        val vm = Fixtures.load<ShowHabitViewModel>("show__yes_no_daily")
        compose.setContent { ShowHabitScreen(vm, onEvent = { events += it }) }
    }

    @Test
    fun parity_tags_mark_the_cards_shown_without_their_margins() {
        showYesNoDaily()
        val shown =
            listOf(
                ShowHabitTags.SUBTITLE, ShowHabitTags.OVERVIEW, ShowHabitTags.SCORE, ShowHabitTags.BAR,
                ShowHabitTags.HISTORY, ShowHabitTags.STREAK, ShowHabitTags.FREQUENCY,
            )
        for (tag in shown) compose.onNodeWithTag(tag).assertExists()
        // A yes/no habit without a description: no target, no notes (parity records them absent).
        compose.onNodeWithTag(ShowHabitTags.TARGET).assertDoesNotExist()
        compose.onNodeWithTag(ShowHabitTags.NOTES).assertDoesNotExist()
        // @style/Card's 3dp side margins are outside the view's bounds.
        val score = compose.onNodeWithTag(ShowHabitTags.SCORE).getBoundsInRoot()
        assertEquals(3f, score.left.value, 1 / 2.625f) // within a pixel
        assertEquals(411f - 3f, score.right.value, 1 / 2.625f)
        assertEquals(0f, compose.onNodeWithTag(ShowHabitTags.SUBTITLE).getBoundsInRoot().left.value, 0.01f)
    }

    /**
     * `detail.scroll` is a vertical scroll container (uiautomator's
     * `scrollable`; Compose's `verticalScroll` also takes mouse-wheel
     * steps on the device, which T5 uses). Robolectric can't inject wheel
     * events, so this scrolls through the container's semantics.
     */
    @Test
    fun the_tagged_container_scrolls_the_cards() {
        val vm = Fixtures.load<ShowHabitViewModel>("show__long_history")
        // A phone-height window, so the cards overflow.
        compose.setContent { Box(Modifier.height(800.dp)) { ShowHabitScreen(vm, onEvent = { events += it }) } }
        val scroll = compose.onNodeWithTag(ShowHabitTags.SCROLL)
        scroll.assert(hasScrollAction())
        val range = scroll.fetchSemanticsNode().config[SemanticsProperties.VerticalScrollAxisRange]
        assertTrue("room to scroll", range.maxValue() > 0f)
        val before = compose.onNodeWithTag(ShowHabitTags.SCORE).getUnclippedBoundsInRoot().top
        scroll.performScrollToNode(hasTestTag(ShowHabitTags.FREQUENCY))
        val after = compose.onNodeWithTag(ShowHabitTags.SCORE).getUnclippedBoundsInRoot().top
        assertTrue("the cards moved up: $before → $after", after < before)
        assertEquals(emptyList<Event>(), events)
    }

    @Test
    fun up_arrow_sends_back() {
        showYesNoDaily()
        compose.onNodeWithContentDescription("Navigate up").performClick()
        assertEquals(listOf<Event>(Event.App(AppEvent.Back)), events)
    }

    @Test
    fun toolbar_icon_and_overflow_items_send_menu_actions() {
        showYesNoDaily()
        compose.onNodeWithContentDescription("Edit").performClick()
        compose.onNodeWithTag("show-habit-overflow").performClick()
        compose.onNodeWithText("Export").performClick()
        compose.onNodeWithTag("show-habit-overflow").performClick()
        compose.onNodeWithText("Archive").performClick()
        compose.onNodeWithTag("show-habit-overflow").performClick()
        compose.onNodeWithText("Delete").performClick()
        assertEquals(
            listOf(ShowMenuAction.EDIT, ShowMenuAction.EXPORT, ShowMenuAction.ARCHIVE, ShowMenuAction.DELETE)
                .map { Event.Detail(DetailEvent.Menu(it)) },
            events,
        )
    }

    @Test
    fun calendar_edit_button_opens_the_history_editor() {
        showYesNoDaily()
        compose.onNodeWithText("EDIT").performClick()
        assertEquals(listOf<Event>(Event.Detail(DetailEvent.OpenHistoryEditor)), events)
    }

    @Test
    fun spinners_send_the_picked_bucket_index() {
        showYesNoDaily()
        // Score: Day Week Month Quarter Year (Week selected); bar: Week Month Quarter Year.
        compose.onAllNodesWithText("Week")[0].performClick()
        compose.onNodeWithText("Quarter").performClick()
        compose.onAllNodesWithText("Week")[1].performClick()
        compose.onAllNodesWithText("Year").filterToOne(hasClickAction()).performClick()
        assertEquals(
            listOf<Event>(
                Event.Detail(DetailEvent.ScoreSpinnerChanged(3)),
                Event.Detail(DetailEvent.BarSpinnerChanged(3)),
            ),
            events,
        )
    }

    @Test
    fun history_editor_tap_and_long_press_send_the_day_under_the_finger() {
        val vm = Fixtures.load<HistoryEditorViewModel>("show__history_editor_yes_no")
        compose.setContent {
            Box(Modifier.testTag("editor")) { HistoryEditorContent(vm, onEvent = { events += it }) }
        }
        // The editor's chart: 411dp − 2 × 16dp wide, 350dp − 2 × 16dp tall, padding 10dp.
        val density = 2.625f
        val w = ((411 - 32) * density).toInt()
        val h = ((350 - 32) * density).toInt()
        val drawer = HistoryChartDrawer(vm.chart, ChartColors.LIGHT, ChartColors.LIGHT.palette(vm.color), padding = 10.0)
        drawer.draw(DpCanvas(Canvas(Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)), density, w, h), 0)
        // Squares are 37dp: the first column's top day, the third column's fourth day.
        val tap = 10.0 + 18 to 10.0 + 37 + 18
        val longPress = 10.0 + 2 * 37 + 18 to 10.0 + 4 * 37 + 18
        val first = requireNotNull(drawer.cellAt(tap.first, tap.second))
        val third = requireNotNull(drawer.cellAt(longPress.first, longPress.second))
        compose.onNodeWithTag("history-editor").performTouchInput {
            click(Offset(tap.first.toFloat().dp.toPx(), tap.second.toFloat().dp.toPx()))
        }
        compose.onNodeWithTag("history-editor").performTouchInput {
            longClick(Offset(longPress.first.toFloat().dp.toPx(), longPress.second.toFloat().dp.toPx()))
        }
        assertEquals(
            listOf<Event>(
                Event.Detail(DetailEvent.HistoryTapped(first.day)),
                Event.Detail(DetailEvent.HistoryLongPressed(third.day)),
            ),
            events,
        )
    }
}
