package com.idanreed.habits.testing

import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RoborazziOptions
import com.github.takahirom.roborazzi.RoborazziTaskType
import com.github.takahirom.roborazzi.roborazziSystemPropertyTaskType

/**
 * Golden screenshots: `src/test/screenshots/<name>.png` in the module.
 *
 * A plain `testDebugUnitTest` (T2, `nix run .#verify`) **verifies** them:
 * a missing or different golden fails the test. Roborazzi's own tasks keep
 * their meaning (`recordRoborazziDebug` or `-Proborazzi.test.record=true`
 * rewrites, `compareRoborazziDebug` writes diffs to `build/outputs/roborazzi`).
 * Update goldens only together with a viewed diff.
 */
@OptIn(ExperimentalRoborazziApi::class)
object Screenshots {
    val options: RoborazziOptions
        get() {
            val requested = roborazziSystemPropertyTaskType()
            return RoborazziOptions(
                taskType = if (requested.isEnabled()) requested else RoborazziTaskType.Verify,
                compareOptions = RoborazziOptions.CompareOptions(changeThreshold = 0f),
            )
        }

    fun path(name: String) = "src/test/screenshots/$name.png"
}
