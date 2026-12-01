package com.idanreed.habits

import com.idanreed.habits.shared.AboutVm
import com.idanreed.habits.shared.DialogVm
import com.idanreed.habits.shared.EditVm
import com.idanreed.habits.shared.HistoryEditorViewModel
import com.idanreed.habits.shared.IntroVm
import com.idanreed.habits.shared.ListVm
import com.idanreed.habits.shared.ReminderNotification
import com.idanreed.habits.shared.ReminderSchedule
import com.idanreed.habits.shared.SettingsVm
import com.idanreed.habits.shared.ShowHabitViewModel
import com.idanreed.habits.shared.SnoozePickerViewModel
import com.idanreed.habits.shared.SyncVm
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.shared.WidgetPickerViewModel
import com.idanreed.habits.shared.WidgetViewModel
import java.io.File
import kotlin.reflect.KClass
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Every view-model fixture decodes into the generated Kotlin type its prefix
 * names (docs/core.md, "Fixtures"), with no field left over, and survives a
 * bincode round trip. A ViewModel change that the Kotlin types don't follow
 * fails here.
 */
class FixtureDecodeTest {
    private fun typeOf(name: String): KClass<*> =
        when {
            name.startsWith("app__") -> ViewModel::class
            name.startsWith("list__") -> ListVm::class
            name.startsWith("edit__") -> EditVm::class
            name.startsWith("settings__") -> SettingsVm::class
            name.startsWith("dialog__") -> DialogVm::class
            name.startsWith("intro__") -> IntroVm::class
            name.startsWith("about__") -> AboutVm::class
            name.startsWith("sync__") -> SyncVm::class
            name.startsWith("show__history_editor") -> HistoryEditorViewModel::class
            name.startsWith("show__") -> ShowHabitViewModel::class
            name.startsWith("widget__picker") -> WidgetPickerViewModel::class
            name.startsWith("widget__") -> WidgetViewModel::class
            name == "notification__schedule" -> ReminderSchedule::class
            name == "notification__snooze_picker" -> SnoozePickerViewModel::class
            name.startsWith("notification__") -> ReminderNotification::class
            else -> error("unknown fixture prefix: $name")
        }

    @Test
    fun everyFixtureDecodes() {
        val names = FixtureJson.dir.listFiles().orEmpty().map { it.name.removeSuffix(".json") }.sorted()
        assertTrue("no fixtures in ${FixtureJson.dir}", names.size >= 60)
        for (name in names) {
            val value = FixtureJson.decode(File(FixtureJson.dir, "$name.json").readText(), typeOf(name))
            requireNotNull(value) { "$name decoded to null" }
            // The generated serializer accepts what the decoder built.
            val bytes = value.javaClass.getMethod("bincodeSerialize").invoke(value) as ByteArray
            assertTrue(name, bytes.isNotEmpty())
        }
    }

    @Test
    fun bincodeRoundTripsTheAppViewModel() {
        val vm = FixtureJson.load<ViewModel>("app__list")
        val again = ViewModel.bincodeDeserialize(vm.bincodeSerialize())
        assertEquals(vm, again)
        assertArrayEquals(vm.bincodeSerialize(), again.bincodeSerialize())
    }

    @Test
    fun snakeCaseMatchesSerde() {
        assertEquals("is_24_hour", FixtureJson.snake("is24Hour"))
        assertEquals("x_times_per_y_days_label", FixtureJson.snake("xTimesPerYDaysLabel"))
        assertEquals("app_name", FixtureJson.snake("appName"))
    }
}
