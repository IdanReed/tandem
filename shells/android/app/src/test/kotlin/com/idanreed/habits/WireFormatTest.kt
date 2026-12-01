package com.idanreed.habits

import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.AuthResult
import com.idanreed.habits.shared.Effect
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.ListEvent
import com.idanreed.habits.shared.Request
import com.idanreed.habits.shared.Requests
import com.idanreed.habits.shared.TimeOperation
import com.idanreed.habits.shared.TimeResult
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The generated Kotlin types speak the same bincode as the Rust core. The
 * byte fixtures are asserted on the Rust side too
 * (crates/ffi/tests/bridge.rs, `wire_format_fixtures`), so a drift on either
 * side fails a test.
 */
class WireFormatTest {
    private fun bytes(vararg b: Int) = ByteArray(b.size) { b[it].toByte() }

    @Test
    fun eventsEncodeAsNestedVariantIndices() {
        // Event::App = 0, AppEvent::Foreground = 1
        assertArrayEquals(bytes(0, 0, 0, 0, 1, 0, 0, 0), Event.App(AppEvent.Foreground).bincodeSerialize())
        // Event::List = 1, ListEvent::CreateHabit = 6
        assertArrayEquals(bytes(1, 0, 0, 0, 6, 0, 0, 0), Event.List(ListEvent.CreateHabit).bincodeSerialize())
    }

    @Test
    fun effectOutputsEncode() {
        // TimeResult::Now = 0, epoch_ms i64, utc_offset_ms i32
        assertArrayEquals(
            bytes(0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0),
            TimeResult.Now(1, 2).bincodeSerialize(),
        )
        // AuthResult::Session = 0, Option::None = 0
        assertArrayEquals(bytes(0, 0, 0, 0, 0), AuthResult.Session(null).bincodeSerialize())
    }

    @Test
    fun timeRequestBatchDecodes() {
        // Vec len 1 (u64), id 7 (u32), Effect variant 2 = Time, TimeOperation::Now = 0
        val wire = bytes(1, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0)
        val requests = Requests.bincodeDeserialize(wire).value
        assertEquals(listOf(Request(7u, Effect.Time(TimeOperation.Now))), requests)
    }
}
