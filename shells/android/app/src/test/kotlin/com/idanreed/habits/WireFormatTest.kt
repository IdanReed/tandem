package com.idanreed.habits

import com.idanreed.habits.shared.Effect
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.RenderOperation
import com.idanreed.habits.shared.Request
import com.idanreed.habits.shared.Requests
import com.idanreed.habits.shared.ViewModel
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
    fun eventsEncodeAsVariantIndex() {
        assertArrayEquals(bytes(0, 0, 0, 0), Event.START.bincodeSerialize())
        assertArrayEquals(bytes(1, 0, 0, 0), Event.INCREMENT.bincodeSerialize())
        assertArrayEquals(bytes(2, 0, 0, 0), Event.DECREMENT.bincodeSerialize())
        assertArrayEquals(bytes(3, 0, 0, 0), Event.RESET.bincodeSerialize())
    }

    @Test
    fun viewModelDecodes() {
        // u64 length 2, then UTF-8 "-7"
        val wire = bytes(2, 0, 0, 0, 0, 0, 0, 0, '-'.code, '7'.code)
        assertEquals(ViewModel("-7"), ViewModel.bincodeDeserialize(wire))
        assertArrayEquals(wire, ViewModel("-7").bincodeSerialize())
    }

    @Test
    fun renderRequestBatchDecodes() {
        // Vec len 1 (u64), id 7 (u32), Effect variant 0 = Render (unit payload)
        val wire = bytes(1, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0)
        val requests = Requests.bincodeDeserialize(wire).value
        assertEquals(listOf(Request(7u, Effect.Render(RenderOperation))), requests)
    }
}
