package com.idanreed.habits

import com.idanreed.habits.notify.NotifyEffects.Companion.fireInstant
import java.time.Instant
import java.time.ZoneId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Reminder fire times on DST nights (docs/core.md, "Time zones and DST"),
 * as the Android alarm scheduler resolves them. Chicago, 2026: clocks go
 * 02:00 → 03:00 on Mar 8 and 02:00 → 01:00 on Nov 1.
 */
class ReminderTimesTest {
    private val chicago = ZoneId.of("America/Chicago")
    private val longAgo = 0L

    private fun at(iso: String) = Instant.parse(iso).toEpochMilli()

    @Test
    fun anOrdinaryTimeIsThatLocalInstant() {
        assertEquals(at("2026-06-01T13:30:00Z"), fireInstant("2026-06-01", 8, 30, chicago, longAgo))
    }

    @Test
    fun aTimeInTheSpringForwardGapFiresWhenTheGapEnds() {
        // 02:30 doesn't exist; the gap ends at 03:00 CDT (08:00Z), not 03:30.
        assertEquals(at("2026-03-08T08:00:00Z"), fireInstant("2026-03-08", 2, 30, chicago, longAgo))
    }

    @Test
    fun aRepeatedTimeOnTheFallBackNightFiresAtItsFirstOccurrence() {
        // 01:30 happens at 06:30Z (CDT) and again at 07:30Z (CST).
        assertEquals(at("2026-11-01T06:30:00Z"), fireInstant("2026-11-01", 1, 30, chicago, longAgo))
    }

    @Test
    fun aFireAlreadyInThePastIsDropped() {
        // A replan in the repeated hour (01:15 CST = 07:15Z) lists 01:30 again:
        // its first occurrence was an hour ago, so it is not armed.
        assertNull(fireInstant("2026-11-01", 1, 30, chicago, at("2026-11-01T07:15:00Z")))
        // Nor is anything earlier than now, by a minute.
        assertNull(fireInstant("2026-06-01", 8, 30, chicago, at("2026-06-01T13:31:00Z")))
        assertEquals(at("2026-06-01T13:30:00Z"), fireInstant("2026-06-01", 8, 30, chicago, at("2026-06-01T13:30:00Z")))
    }
}
