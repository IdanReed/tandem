// Request parsing and habit construction. Parsing is strict (unknown keys are
// errors) so schema drift between this harness and crates/oracle fails loudly.
package habits.oracle

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import org.isoron.platform.time.DayOfWeek
import org.isoron.platform.time.LocalDate
import org.isoron.platform.time.setFirstWeekday
import org.isoron.platform.time.setToday
import org.isoron.uhabits.core.commands.CreateHabitCommand
import org.isoron.uhabits.core.models.Entry
import org.isoron.uhabits.core.models.Frequency
import org.isoron.uhabits.core.models.Habit
import org.isoron.uhabits.core.models.HabitList
import org.isoron.uhabits.core.models.HabitType
import org.isoron.uhabits.core.models.ModelFactory
import org.isoron.uhabits.core.models.NumericalHabitType
import org.isoron.uhabits.core.models.PaletteColor
import org.isoron.uhabits.core.models.Reminder
import org.isoron.uhabits.core.models.WeekdayList
import org.isoron.uhabits.core.models.memory.MemoryModelFactory

private val SCENARIO_KEYS = setOf("id", "op", "today", "firstWeekday", "habits", "path")
private val HABIT_KEYS = setOf(
    "uuid", "name", "question", "description", "category", "color", "type",
    "freqNum", "freqDen", "targetType", "targetValue", "unit", "archived",
    "position", "reminder", "originalEntries"
)
private val REMINDER_KEYS = setOf("hour", "minute", "days")
private val ENTRY_KEYS = setOf("day", "value", "notes")

class EntrySpec(val day: Int, val value: Int, val notes: String)

/** A habit as described by a request: upstream [Habit] fields plus its original entries. */
class HabitSpec(val model: Habit, val entries: List<EntrySpec>) {
    val uuid: String get() = model.uuid!!
}

class Scenario(
    /** LocalDate.daysSince2000 of "today" (midnight delay already applied). */
    val today: Int?,
    /** Upstream pref_first_weekday convention: 1 = Sunday, 2 = Monday, ..., 7 = Saturday. */
    val firstWeekday: Int?,
    val habits: List<HabitSpec>,
    val path: String?
) {
    val firstWeekdayInt: Int get() = firstWeekday!!
    val firstWeekdayDow: DayOfWeek get() = DayOfWeek.entries[firstWeekday!! - 1]

    /** Installs today/first-weekday into upstream's global state, as HabitsApplication does. */
    fun applyGlobals() {
        setToday(LocalDate(today!!))
        setFirstWeekday(firstWeekdayDow)
    }

    companion object {
        fun parse(o: JsonObject, needsToday: Boolean = true): Scenario {
            o.allowOnly(SCENARIO_KEYS, "request")
            val today = o.optInt("today")
            val firstWeekday = o.optInt("firstWeekday")
            if (needsToday) {
                require(today != null) { "request: missing today" }
                require(firstWeekday != null) { "request: missing firstWeekday" }
            }
            if (firstWeekday != null) {
                require(firstWeekday in 1..7) { "request: firstWeekday must be 1 (Sunday) .. 7 (Saturday)" }
            }
            val habits = (o["habits"]?.asArray("habits") ?: JsonArray(emptyList()))
                .mapIndexed { i, h -> parseHabit(h.asObject("habits[$i]"), i) }
            val uuids = habits.map { it.uuid }
            require(uuids.toSet().size == uuids.size) { "request: duplicate habit uuids $uuids" }
            return Scenario(today, firstWeekday, habits, o.optString("path"))
        }

        private fun parseHabit(o: JsonObject, index: Int): HabitSpec {
            val ctx = "habits[$index]"
            o.allowOnly(HABIT_KEYS, ctx)
            // A detached model; it is copied into the real list by CreateHabitCommand.
            val h = MemoryModelFactory().buildHabit()
            // Habit() draws a random UUID; never let that leak into results.
            h.uuid = o.optString("uuid") ?: "%032x".format(index + 1)
            h.name = o.optString("name") ?: ""
            h.question = o.optString("question") ?: ""
            h.description = o.optString("description") ?: ""
            h.category = o.optString("category") ?: ""
            h.color = PaletteColor(o.optInt("color") ?: 8)
            h.type = HabitType.valueOf(o.optString("type") ?: "YES_NO")
            h.frequency = Frequency(o.optInt("freqNum") ?: 1, o.optInt("freqDen") ?: 1)
            h.targetType = NumericalHabitType.valueOf(o.optString("targetType") ?: "AT_LEAST")
            h.targetValue = o.optDouble("targetValue") ?: 0.0
            h.unit = o.optString("unit") ?: ""
            h.isArchived = o.optBool("archived") ?: false
            h.position = o.optInt("position") ?: 0
            h.reminder = o["reminder"]?.takeIf { it !is JsonNull }?.let {
                val r = it.asObject("$ctx.reminder")
                r.allowOnly(REMINDER_KEYS, "$ctx.reminder")
                Reminder(
                    r.optInt("hour") ?: error("$ctx.reminder: missing hour"),
                    r.optInt("minute") ?: error("$ctx.reminder: missing minute"),
                    WeekdayList(r.optInt("days") ?: 127)
                )
            }
            val entries = (o["originalEntries"]?.asArray("$ctx.originalEntries") ?: JsonArray(emptyList()))
                .mapIndexed { i, e ->
                    val eo = e.asObject("$ctx.originalEntries[$i]")
                    eo.allowOnly(ENTRY_KEYS, "$ctx.originalEntries[$i]")
                    EntrySpec(
                        eo.optInt("day") ?: error("$ctx.originalEntries[$i]: missing day"),
                        eo.optInt("value") ?: error("$ctx.originalEntries[$i]: missing value"),
                        eo.optString("notes") ?: ""
                    )
                }
            return HabitSpec(h, entries)
        }
    }
}

/**
 * Creates [spec] in [list] the way the app does: CreateHabitCommand (copyFrom + add +
 * recompute), then one originalEntries.add per entry (CreateRepetitionCommand without
 * the per-entry recompute; recompute is a pure function of the final entries), then a
 * final recompute. Returns the habit that lives in [list].
 */
fun createHabit(factory: ModelFactory, list: HabitList, spec: HabitSpec): Habit {
    CreateHabitCommand(factory, list, spec.model).run()
    val habit = list.getByUUID(spec.uuid) ?: error("habit ${spec.uuid} vanished after CreateHabitCommand")
    for (e in spec.entries) {
        habit.originalEntries.add(Entry(LocalDate(e.day), e.value, e.notes))
    }
    habit.recompute()
    return habit
}

// --- strict JSON accessors -------------------------------------------------------

fun JsonObject.allowOnly(allowed: Set<String>, ctx: String) {
    val extra = keys - allowed
    require(extra.isEmpty()) { "$ctx: unknown keys $extra" }
}

private fun JsonObject.prim(key: String): JsonPrimitive? {
    val v = this[key] ?: return null
    if (v is JsonNull) return null
    require(v is JsonPrimitive) { "$key: expected a scalar, got $v" }
    return v
}

fun JsonObject.optInt(key: String): Int? = prim(key)?.let {
    require(!it.isString) { "$key: expected a number, got a string" }
    it.intOrNull ?: throw IllegalArgumentException("$key: expected an int, got ${it.content}")
}

fun JsonObject.optDouble(key: String): Double? = prim(key)?.let {
    require(!it.isString) { "$key: expected a number, got a string" }
    it.doubleOrNull ?: throw IllegalArgumentException("$key: expected a number, got ${it.content}")
}

fun JsonObject.optBool(key: String): Boolean? = prim(key)?.let {
    require(!it.isString) { "$key: expected a boolean, got a string" }
    it.booleanOrNull ?: throw IllegalArgumentException("$key: expected a boolean, got ${it.content}")
}

fun JsonObject.optString(key: String): String? = prim(key)?.let {
    require(it.isString) { "$key: expected a string, got ${it.content}" }
    it.content
}

private fun JsonElement.asObject(ctx: String): JsonObject {
    require(this is JsonObject) { "$ctx: expected an object" }
    return jsonObject
}

private fun JsonElement.asArray(ctx: String): JsonArray {
    require(this is JsonArray) { "$ctx: expected an array" }
    return this
}
