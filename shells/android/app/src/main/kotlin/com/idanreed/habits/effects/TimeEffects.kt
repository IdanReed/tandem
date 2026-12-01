package com.idanreed.habits.effects

import android.os.Handler
import android.os.Looper
import com.idanreed.habits.shared.TimeOperation
import com.idanreed.habits.shared.TimeResult
import java.util.TimeZone

/**
 * The core's `Time` effect (ADR 0005: a core-owned effect, not crux_time).
 * `Now` answers the wall clock and the UTC offset at that instant; `After`
 * answers once, after the delay, and is never cancelled (the core ignores
 * stale timers by generation).
 */
class TimeEffects(private val clock: () -> Long = System::currentTimeMillis) {
    private val main = Handler(Looper.getMainLooper())

    fun handle(op: TimeOperation, resolve: (ByteArray) -> Unit) {
        when (op) {
            is TimeOperation.Now -> {
                val now = clock()
                val offset = TimeZone.getDefault().getOffset(now)
                resolve(TimeResult.Now(now, offset).bincodeSerialize())
            }
            is TimeOperation.After ->
                main.postDelayed(
                    { resolve(TimeResult.Elapsed.bincodeSerialize()) },
                    op.millis.toLong().coerceAtLeast(0),
                )
        }
    }
}
