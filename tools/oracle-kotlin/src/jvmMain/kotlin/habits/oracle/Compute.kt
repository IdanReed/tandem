// `compute`: per-habit computed entries, scores, streaks and the detail-screen card
// states, produced by upstream's own presenters (core/ui/screens/habits/show/views).
package habits.oracle

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import org.isoron.platform.time.LocalDate
import org.isoron.platform.time.getToday
import org.isoron.uhabits.core.models.Entry
import org.isoron.uhabits.core.models.Habit
import org.isoron.uhabits.core.models.Score
import org.isoron.uhabits.core.models.ScoreList
import org.isoron.uhabits.core.models.Streak
import org.isoron.uhabits.core.models.StreakList
import org.isoron.uhabits.core.models.memory.MemoryModelFactory
import org.isoron.uhabits.core.ui.screens.habits.show.views.BarCardPresenter
import org.isoron.uhabits.core.ui.screens.habits.show.views.FrequencyCardPresenter
import org.isoron.uhabits.core.ui.screens.habits.show.views.HistoryCardPresenter
import org.isoron.uhabits.core.ui.screens.habits.show.views.OverviewCardPresenter
import org.isoron.uhabits.core.ui.screens.habits.show.views.ScoreCardPresenter
import org.isoron.uhabits.core.ui.screens.habits.show.views.StreakCartPresenter
import org.isoron.uhabits.core.ui.screens.habits.show.views.TargetCardPresenter
import org.isoron.uhabits.core.ui.views.LightTheme

fun compute(s: Scenario): JsonObject {
    s.applyGlobals()
    val factory = MemoryModelFactory()
    val list = factory.buildHabitList()
    val habits = s.habits.map { createHabit(factory, list, it) }
    return buildJsonObject {
        putJsonArray("habits") {
            for (h in habits) add(habitResult(h, s))
        }
    }
}

private val theme = LightTheme()

fun habitResult(habit: Habit, s: Scenario): JsonObject {
    val today = getToday()
    // Read upstream's internal state directly: "the full range upstream computes".
    val scoreMap = privateField<Map<LocalDate, Score>>(ScoreList::class.java, habit.scores, "map")
    val allStreaks = privateField<List<Streak>>(StreakList::class.java, habit.streaks, "list").toList()
    require(scoreMap.isNotEmpty()) { "upstream computed no scores" }
    val scoresFrom = scoreMap.keys.min()
    val scoresTo = scoreMap.keys.max()
    require(scoreMap.size == scoresFrom.daysUntil(scoresTo) + 1) { "score range has holes" }

    return buildJsonObject {
        put("uuid", habit.uuid)
        putJsonObject("frequency") {
            put("numerator", habit.frequency.numerator)
            put("denominator", habit.frequency.denominator)
        }
        put("isCompletedToday", habit.isCompletedToday())
        put("isEnteredToday", habit.isEnteredToday())
        put("computedEntries", entriesJson(habit.computedEntries.getKnown(), withCompleted = true))
        putJsonObject("scores") {
            put("from", scoresFrom.daysSince2000)
            put("to", scoresTo.daysSince2000)
            // ScoreList.getByInterval order: newest first.
            put("values", JsonArray(habit.scores.getByInterval(scoresFrom, scoresTo).map { JsonPrimitive(it.value) }))
        }
        // StreakList's internal order straight after recompute (newest first); read
        // before getBest(), which re-sorts the internal list in place.
        put("streaks", streaksJson(allStreaks))
        put("bestStreaks", streaksJson(StreakCartPresenter.buildState(habit, theme).bestStreaks))

        val overview = OverviewCardPresenter.buildState(habit, theme)
        putJsonObject("overview") {
            put("scoreToday", overview.scoreToday)
            put("scoreMonthDiff", overview.scoreMonthDiff)
            put("scoreYearDiff", overview.scoreYearDiff)
            put("totalCount", overview.totalCount)
        }

        putJsonArray("scoreCard") {
            for (pos in ScoreCardPresenter.BUCKET_SIZES.indices) {
                val state = ScoreCardPresenter.buildState(habit, s.firstWeekdayInt, pos, theme)
                addJsonObject {
                    put("bucketSize", state.bucketSize)
                    putJsonArray("scores") {
                        for (score in state.scores) {
                            addJsonObject {
                                put("day", score.date.daysSince2000)
                                put("value", score.value)
                            }
                        }
                    }
                }
            }
        }

        putJsonArray("barCard") {
            val sizes = if (habit.isNumerical) BarCardPresenter.numericalBucketSizes else BarCardPresenter.boolBucketSizes
            for (pos in sizes.indices) {
                val state = BarCardPresenter.buildState(
                    habit = habit,
                    firstWeekday = s.firstWeekdayInt,
                    numericalSpinnerPosition = if (habit.isNumerical) pos else 0,
                    boolSpinnerPosition = if (habit.isNumerical) 0 else pos,
                    theme = theme
                )
                addJsonObject {
                    put("bucketSize", state.bucketSize)
                    putJsonArray("entries") {
                        for (e in state.entries) {
                            addJsonObject {
                                put("day", e.date.daysSince2000)
                                put("value", e.value)
                            }
                        }
                    }
                }
            }
        }

        // HashMap<LocalDate, Array<Int>>, emitted sorted by month (oldest first).
        // counts[0] = Saturday, counts[1] = Sunday, ..., counts[6] = Friday.
        putJsonArray("frequencyCard") {
            val state = FrequencyCardPresenter.buildState(habit, s.firstWeekdayDow, theme)
            for ((month, counts) in state.frequency.entries.sortedBy { it.key }) {
                addJsonObject {
                    put("day", month.daysSince2000)
                    put("counts", JsonArray(counts.map { JsonPrimitive(it) }))
                }
            }
        }

        val target = TargetCardPresenter.buildState(habit, s.firstWeekdayInt, theme)
        putJsonObject("targetCard") {
            put("values", JsonArray(target.values.map { JsonPrimitive(it) }))
            put("targets", JsonArray(target.targets.map { JsonPrimitive(it) }))
            put("intervals", JsonArray(target.intervals.map { JsonPrimitive(it) }))
        }

        val history = HistoryCardPresenter.buildState(habit, s.firstWeekdayDow, theme)
        putJsonObject("historyCard") {
            put("today", history.today.daysSince2000)
            put("firstWeekday", history.firstWeekday.name)
            put("defaultSquare", history.defaultSquare.name)
            put("series", JsonArray(history.series.map { JsonPrimitive(it.name) }))
            put("notesIndicators", JsonArray(history.notesIndicators.map { JsonPrimitive(it) }))
        }
        check(today == getToday())
    }
}

fun entriesJson(entries: List<Entry>, withCompleted: Boolean): JsonArray = JsonArray(
    entries.map { e ->
        buildJsonObject {
            put("day", e.date.daysSince2000)
            put("value", e.value)
            if (e.notes.isNotEmpty()) put("notes", e.notes)
            if (withCompleted) put("completed", e.completed)
        }
    }
)

private fun streaksJson(streaks: List<Streak>): JsonArray = JsonArray(
    streaks.map { s ->
        buildJsonObject {
            put("start", s.start.daysSince2000)
            put("end", s.end.daysSince2000)
            put("length", s.length)
        }
    }
)

@Suppress("UNCHECKED_CAST")
private fun <T> privateField(cls: Class<*>, target: Any, name: String): T {
    val field = cls.getDeclaredField(name)
    field.isAccessible = true
    return field.get(target) as T
}
