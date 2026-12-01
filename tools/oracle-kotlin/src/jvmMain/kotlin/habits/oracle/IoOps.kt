// IO operations: CSV export, Loop .db export/import, raw .db dump.
package habits.oracle

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import org.isoron.platform.io.Database
import org.isoron.platform.io.JavaDatabaseOpener
import org.isoron.platform.io.JavaUserFile
import org.isoron.platform.io.migrateTo
import org.isoron.platform.io.setVersion
import org.isoron.uhabits.core.DATABASE_VERSION
import org.isoron.uhabits.core.commands.CommandRunner
import org.isoron.uhabits.core.io.HabitsCSVExporter
import org.isoron.uhabits.core.io.LoopDBImporter
import org.isoron.uhabits.core.models.Habit
import org.isoron.uhabits.core.models.memory.MemoryModelFactory
import org.isoron.uhabits.core.models.sqlite.SQLModelFactory
import org.isoron.uhabits.core.tasks.CoroutineTaskRunner
import java.io.ByteArrayInputStream
import java.nio.file.Files
import java.nio.file.Paths
import java.nio.file.StandardCopyOption
import java.sql.DriverManager
import java.util.zip.ZipInputStream

/**
 * CSV export of every habit, as ListHabitsBehavior.onExportCSV does
 * (`HabitsCSVExporter(habitList, habitList.toList())`). Returns the zip's entries in
 * archive order. Zip bytes are not returned: entries carry wall-clock mtimes.
 */
fun csvExport(s: Scenario): JsonObject {
    s.applyGlobals()
    val factory = MemoryModelFactory()
    val list = factory.buildHabitList()
    for (spec in s.habits) createHabit(factory, list, spec)
    val bytes = runBlocking { HabitsCSVExporter(list, list.toList()).writeArchive() }
    return buildJsonObject {
        putJsonArray("files") {
            ZipInputStream(ByteArrayInputStream(bytes)).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    val content = zip.readBytes().toString(Charsets.UTF_8)
                    addJsonObject {
                        put("name", entry.name)
                        put("content", content)
                    }
                }
            }
        }
    }
}

/**
 * Loop .db export: a fresh app database (version 8, migrated to DATABASE_VERSION, as
 * HabitsDatabaseOpener.onCreate does) filled through SQLiteHabitList/SQLiteEntryList,
 * written to `path`. The app's export is a byte copy of that database file.
 */
fun dbExport(s: Scenario): JsonObject {
    s.applyGlobals()
    val path = Paths.get(requireNotNull(s.path) { "dbExport: missing path" }).toAbsolutePath()
    Files.deleteIfExists(path)
    path.parent?.let { Files.createDirectories(it) }
    val db = openAppDatabase(path.toString())
    try {
        val factory = SQLModelFactory(db)
        val list = factory.buildHabitList()
        // SQLiteHabitList.add assigns position = size(); add in position order so the
        // stored positions keep the scenario's relative order.
        for (spec in s.habits.sortedBy { it.model.position }) createHabit(factory, list, spec)
    } finally {
        db.close()
    }
    return buildJsonObject {
        put("path", path.toString())
        put("dump", dumpDatabase(path.toString()))
    }
}

/**
 * Loop .db import (LoopDBImporter) into an app database that already holds the
 * scenario's habits (merge by UUID). The input file is copied first: upstream
 * migrates the file it imports in place.
 */
fun dbImport(s: Scenario): JsonObject {
    s.applyGlobals()
    val source = Paths.get(requireNotNull(s.path) { "dbImport: missing path" }).toAbsolutePath()
    require(Files.isRegularFile(source)) { "dbImport: no such file: $source" }
    val sourceVersion = DriverManager.getConnection("jdbc:sqlite:$source").use { conn ->
        conn.createStatement().use { st -> st.executeQuery("PRAGMA user_version").use { it.next(); it.getInt(1) } }
    }
    val copy = Files.createTempFile("oracle-import-", ".db")
    val app = Files.createTempFile("oracle-app-", ".db")
    Files.delete(app)
    try {
        Files.copy(source, copy, StandardCopyOption.REPLACE_EXISTING)
        val db = openAppDatabase(app.toString())
        try {
            val factory = SQLModelFactory(db)
            val list = factory.buildHabitList()
            for (spec in s.habits.sortedBy { it.model.position }) createHabit(factory, list, spec)
            val taskRunner = CoroutineTaskRunner(Dispatchers.Unconfined, Dispatchers.Unconfined)
            val importer = LoopDBImporter(
                list,
                factory,
                JavaDatabaseOpener(),
                CommandRunner(taskRunner),
                StderrLogging,
                HarnessFileOpener
            )
            val file = JavaUserFile(copy)
            val canHandle = runBlocking { importer.canHandle(file) }
            if (canHandle) runBlocking { importer.importHabitsFromFile(file) }
            return buildJsonObject {
                put("sourceVersion", sourceVersion)
                put("canHandle", canHandle)
                putJsonArray("habits") {
                    for (h in list) add(habitJson(h))
                }
            }
        } finally {
            db.close()
        }
    } finally {
        Files.deleteIfExists(copy)
        Files.deleteIfExists(app)
    }
}

/** Raw rows of every table (except sqlite_*), ordered by rowid, plus user_version. */
fun dbDump(s: Scenario): JsonObject {
    val path = Paths.get(requireNotNull(s.path) { "dbDump: missing path" }).toAbsolutePath()
    require(Files.isRegularFile(path)) { "dbDump: no such file: $path" }
    return dumpDatabase(path.toString())
}

private fun openAppDatabase(path: String): Database {
    val db = JavaDatabaseOpener().open(path)
    db.setVersion(8)
    runBlocking { db.migrateTo(DATABASE_VERSION) { v -> loadMigration(v) } }
    return db
}

suspend fun loadMigration(version: Int): String =
    HarnessFileOpener.openResourceFile("migrations/%02d.sql".format(version)).lines().joinToString("\n")

/** A habit as stored (upstream field names, as accepted in requests) plus its id. */
private fun habitJson(h: Habit): JsonObject = buildJsonObject {
    put("id", h.id)
    put("uuid", h.uuid)
    put("name", h.name)
    put("question", h.question)
    put("description", h.description)
    put("category", h.category)
    put("color", h.color.paletteIndex)
    put("type", h.type.name)
    put("freqNum", h.frequency.numerator)
    put("freqDen", h.frequency.denominator)
    put("targetType", h.targetType.name)
    put("targetValue", h.targetValue)
    put("unit", h.unit)
    put("archived", h.isArchived)
    put("position", h.position)
    val r = h.reminder
    if (r == null) {
        put("reminder", JsonNull)
    } else {
        putJsonObject("reminder") {
            put("hour", r.hour)
            put("minute", r.minute)
            put("days", r.days.toInteger())
        }
    }
    put("originalEntries", entriesJson(h.originalEntries.getKnown(), withCompleted = false))
}

private fun dumpDatabase(path: String): JsonObject =
    DriverManager.getConnection("jdbc:sqlite:$path").use { conn ->
        val version = conn.createStatement().use { st ->
            st.executeQuery("PRAGMA user_version").use { it.next(); it.getInt(1) }
        }
        val tables = mutableListOf<String>()
        conn.createStatement().use { st ->
            st.executeQuery(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
            ).use { rs -> while (rs.next()) tables += rs.getString(1) }
        }
        buildJsonObject {
            put("userVersion", version)
            putJsonObject("tables") {
                for (table in tables) {
                    putJsonArray(table) {
                        conn.createStatement().use { st ->
                            st.executeQuery("SELECT * FROM \"$table\" ORDER BY rowid").use { rs ->
                                val md = rs.metaData
                                while (rs.next()) {
                                    addJsonObject {
                                        for (i in 1..md.columnCount) put(md.getColumnName(i), sqlValue(rs.getObject(i)))
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

private fun sqlValue(v: Any?): JsonElement = when (v) {
    null -> JsonNull
    is Int -> JsonPrimitive(v)
    is Long -> JsonPrimitive(v)
    is Double -> JsonPrimitive(v)
    is Float -> JsonPrimitive(v.toDouble())
    is String -> JsonPrimitive(v)
    is ByteArray -> JsonPrimitive("blob:" + v.joinToString("") { "%02x".format(it) })
    else -> JsonPrimitive(v.toString())
}
