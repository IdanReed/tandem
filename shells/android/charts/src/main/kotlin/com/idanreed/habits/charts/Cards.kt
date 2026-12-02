package com.idanreed.habits.charts

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.shared.BarCardViewModel
import com.idanreed.habits.shared.BucketSelector
import com.idanreed.habits.shared.FrequencyCardViewModel
import com.idanreed.habits.shared.HistoryCardViewModel
import com.idanreed.habits.shared.NotesCardViewModel
import com.idanreed.habits.shared.OverviewCardViewModel
import com.idanreed.habits.shared.ScoreCardViewModel
import com.idanreed.habits.shared.StreakCardViewModel
import com.idanreed.habits.shared.SubtitleCardViewModel
import com.idanreed.habits.shared.TargetCardViewModel

// Layout constants from upstream's res/values/{dimens,styles}.xml and the
// show_habit_*.xml layouts.
private val SMALL_TEXT = 14.sp
private val REGULAR_TEXT = 16.sp

/**
 * Test tags of the screen's parts, as `tools/parity/screens.json` names them
 * (T5 crops each card by its tag, exposed as a resource id).
 */
object ShowHabitTags {
    const val SCROLL = "detail.scroll"
    const val SUBTITLE = "card.subtitle"
    const val NOTES = "card.notes"
    const val OVERVIEW = "card.overview"
    const val TARGET = "card.target"
    const val SCORE = "card.score"
    const val BAR = "card.bar"
    const val HISTORY = "card.history"
    const val STREAK = "card.streak"
    const val FREQUENCY = "card.frequency"
}

/**
 * `@style/Card`: 3dp side margins, 1dp apart, elevation 1dp, `cardBgColor`.
 * `tag` marks the card's bounds without its margins, like upstream's view.
 */
@Composable
internal fun Card(
    colors: ChartColors,
    tag: String,
    modifier: Modifier = Modifier,
    paddingTop: Dp = 16.dp,
    paddingBottom: Dp = 16.dp,
    horizontalAlignment: Alignment.Horizontal = Alignment.Start,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier
            .padding(start = 3.dp, end = 3.dp, bottom = 1.dp)
            .testTag(tag)
            .fillMaxWidth()
            .shadow(1.dp)
            .background(Color(colors.cardBackground))
            .padding(start = 16.dp, top = paddingTop, end = 4.dp, bottom = paddingBottom),
        horizontalAlignment = horizontalAlignment,
        content = content,
    )
}

/** `@style/CardHeader`: 16sp in the habit colour, 12dp above the content. */
@Composable
internal fun CardHeader(title: String, color: Int, modifier: Modifier = Modifier) {
    ViewText(title, REGULAR_TEXT, color, modifier.padding(bottom = 12.dp))
}

/** `show_habit_subtitle.xml` in `@style/ShowHabit.Subtitle`. */
@Composable
fun SubtitleCard(card: SubtitleCardViewModel, colors: ChartColors, habitColor: Int, modifier: Modifier = Modifier) {
    Column(
        modifier
            .testTag(ShowHabitTags.SUBTITLE)
            .fillMaxWidth()
            .shadow(2.dp)
            .background(Color(colors.headerBackground))
            .padding(start = 60.dp, top = 15.dp, end = 10.dp, bottom = 10.dp),
    ) {
        card.question?.let {
            ViewText(it, REGULAR_TEXT, habitColor, Modifier.fillMaxWidth().padding(bottom = 8.dp))
        }
        Row(Modifier.padding(bottom = 8.dp), verticalAlignment = GravityCenterVertically) {
            card.target?.let { target ->
                ViewText(target.glyph.text, 16.sp, colors.contrast60, family = FontAwesome.family)
                ViewText(
                    target.label,
                    SMALL_TEXT,
                    colors.contrast60,
                    Modifier.padding(start = 4.dp, end = 16.dp).widthIn(max = 14.dp * 7),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            ViewText(FontAwesome.CALENDAR, SMALL_TEXT, colors.contrast60, family = FontAwesome.family)
            ViewText(card.frequencyLabel, SMALL_TEXT, colors.contrast60, Modifier.padding(start = 4.dp, end = 16.dp))
            ViewText(FontAwesome.BELL_O, SMALL_TEXT, colors.contrast60, family = FontAwesome.family)
            ViewText(card.reminderLabel, SMALL_TEXT, colors.contrast60, Modifier.padding(start = 4.dp, top = 1.dp))
        }
        card.category?.let { category ->
            Row(verticalAlignment = GravityCenterVertically) {
                ViewText(FontAwesome.TAG, SMALL_TEXT, colors.contrast60, family = FontAwesome.family)
                ViewText(
                    category,
                    SMALL_TEXT,
                    colors.contrast60,
                    Modifier.padding(start = 4.dp),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** `show_habit_notes.xml`. */
@Composable
fun NotesCard(card: NotesCardViewModel, colors: ChartColors, modifier: Modifier = Modifier) {
    Card(colors, ShowHabitTags.NOTES, modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        ViewText(card.text, SMALL_TEXT, colors.contrast100, Modifier.fillMaxWidth())
    }
}

/** `show_habit_overview.xml`: the ring and four figures (weights 5:4:4:4:4). */
@Composable
fun OverviewCard(card: OverviewCardViewModel, colors: ChartColors, habitColor: Int, modifier: Modifier = Modifier) {
    Card(colors, ShowHabitTags.OVERVIEW, modifier, paddingTop = 12.dp) {
        CardHeader(card.title, habitColor)
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(5f), contentAlignment = Alignment.Center) {
                ScoreRing(card.ringFraction, colors, habitColor, Modifier.size(30.dp))
            }
            val inactive = colors.contrast60
            Figure(card.scoreLabel, habitColor, card.scoreCaption, colors, Modifier.weight(4f))
            Figure(
                card.monthDiffLabel,
                if (card.monthDiffPositive) habitColor else inactive,
                card.monthCaption,
                colors,
                Modifier.weight(4f),
            )
            Figure(
                card.yearDiffLabel,
                if (card.yearDiffPositive) habitColor else inactive,
                card.yearCaption,
                colors,
                Modifier.weight(4f),
            )
            Figure(card.totalLabel, habitColor, card.totalCaption, colors, Modifier.weight(4f))
        }
    }
}

@Composable
private fun Figure(value: String, color: Int, caption: String, colors: ChartColors, modifier: Modifier) {
    Column(modifier) {
        ViewText(value, SMALL_TEXT, color)
        ViewText(caption, SMALL_TEXT, colors.contrast60)
    }
}

/** `show_habit_target.xml`. */
@Composable
fun TargetCard(card: TargetCardViewModel, colors: ChartColors, habitColor: Int, modifier: Modifier = Modifier) {
    Card(colors, ShowHabitTags.TARGET, modifier, paddingTop = 12.dp) {
        CardHeader(card.title, habitColor)
        TargetChart(card.chart, colors, habitColor, Modifier.fillMaxWidth())
    }
}

/** The header row of the score and bar cards: title left, spinner right. */
@Composable
private fun HeaderWithSpinner(
    title: String,
    bucket: BucketSelector,
    colors: ChartColors,
    habitColor: Int,
    onSelect: (Int) -> Unit,
) {
    Box(Modifier.fillMaxWidth()) {
        CardHeader(title, habitColor, Modifier.align(Alignment.TopStart))
        BucketSpinner(bucket, colors, onSelect, Modifier.align(Alignment.TopEnd))
    }
}

/**
 * An `AppCompatSpinner` in `@style/SmallSpinner` (22dp tall): as wide as its
 * widest option (`simple_spinner_item`, 8dp padding either side, the text at
 * the start), then the background's 48dp arrow area.
 */
@Composable
internal fun BucketSpinner(
    bucket: BucketSelector,
    colors: ChartColors,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    var open by remember { mutableStateOf(false) }
    // colorControlNormal (textColorSecondary) tints the arrow.
    val arrow = if (colors.isDark) 0xB3FFFFFF.toInt() else 0x8A000000.toInt()
    Box(modifier) {
        Row(
            Modifier.height(22.dp).clickable { open = true },
            verticalAlignment = GravityCenterVertically,
        ) {
            Box(Modifier.padding(horizontal = 8.dp)) {
                // Every option takes part in the width; only the selected one shows.
                for (option in bucket.options) {
                    ViewText(option, SMALL_TEXT, colors.contrast60, Modifier.alpha(0f).clearAndSetSemantics {})
                }
                ViewText(bucket.options.getOrElse(bucket.selected) { "" }, SMALL_TEXT, colors.contrast60)
            }
            Box(Modifier.width(48.dp), contentAlignment = Alignment.Center) {
                Image(Icons.ArrowDropDown, null, Modifier.size(24.dp), colorFilter = ColorFilter.tint(Color(arrow)))
            }
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            bucket.options.forEachIndexed { index, label ->
                DropdownMenuItem(
                    text = { Text(label) },
                    onClick = {
                        open = false
                        if (index != bucket.selected) onSelect(index)
                    },
                )
            }
        }
    }
}

/** `show_habit_score.xml`: chart 220dp. */
@Composable
fun ScoreCard(
    card: ScoreCardViewModel,
    colors: ChartColors,
    habitColor: Int,
    onBucketSelected: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(colors, ShowHabitTags.SCORE, modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        HeaderWithSpinner(card.title, card.bucket, colors, habitColor, onBucketSelected)
        ScoreChart(card.chart, colors, habitColor, Modifier.fillMaxWidth().height(220.dp))
    }
}

/** `show_habit_bar.xml`: chart 220dp. */
@Composable
fun BarCard(
    card: BarCardViewModel,
    colors: ChartColors,
    habitColor: Int,
    onBucketSelected: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(colors, ShowHabitTags.BAR, modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        HeaderWithSpinner(card.title, card.bucket, colors, habitColor, onBucketSelected)
        BarChart(card.chart, colors, habitColor, Modifier.fillMaxWidth().height(220.dp))
    }
}

/** `show_habit_history.xml`: chart 160dp, then the borderless "EDIT" button. */
@Composable
fun HistoryCard(
    card: HistoryCardViewModel,
    colors: ChartColors,
    habitColor: Int,
    onEdit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(colors, ShowHabitTags.HISTORY, modifier, paddingBottom = 0.dp, horizontalAlignment = Alignment.CenterHorizontally) {
        CardHeader(card.title, habitColor, Modifier.fillMaxWidth())
        HistoryChart(card.chart, colors, habitColor, Modifier.fillMaxWidth().height(160.dp))
        Box(
            Modifier
                .heightIn(min = 48.dp)
                .widthIn(min = 88.dp)
                .clickable(onClick = onEdit)
                .padding(horizontal = 16.dp),
            contentAlignment = Alignment.Center,
        ) {
            // Widget.AppCompat.Button.Borderless: medium, all caps; @color/grey_400.
            ViewText(
                card.editLabel.uppercase(),
                SMALL_TEXT,
                0xFFBDBDBD.toInt(),
                weight = FontWeight.Medium,
                align = TextAlign.Center,
            )
        }
    }
}

/** `show_habit_streak.xml`. */
@Composable
fun StreakCard(card: StreakCardViewModel, colors: ChartColors, habitColor: Int, modifier: Modifier = Modifier) {
    Card(colors, ShowHabitTags.STREAK, modifier) {
        CardHeader(card.title, habitColor)
        StreakChart(card.chart, colors, habitColor, Modifier.fillMaxWidth())
    }
}

/** `show_habit_frequency.xml`: chart 200dp. */
@Composable
fun FrequencyCard(card: FrequencyCardViewModel, colors: ChartColors, habitColor: Int, modifier: Modifier = Modifier) {
    Card(colors, ShowHabitTags.FREQUENCY, modifier) {
        CardHeader(card.title, habitColor)
        FrequencyChart(card.chart, colors, habitColor, Modifier.fillMaxWidth().height(200.dp))
    }
}
