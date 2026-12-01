// Oracle CLI: answers JSON scenarios with ground truth from upstream uhabits-core.
//
// Protocol (docs/oracle.md): JSON Lines on stdin, one response line per request on
// stdout, flushed after every line, so one JVM serves any number of cases and a
// caller may also drive it interactively (request, wait, response).
//
//   oracle-kotlin            batch mode (default)
//   oracle-kotlin --single   read all of stdin as one JSON request
//   oracle-kotlin --pretty   like --single, pretty-printed response
package habits.oracle

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import java.io.FileDescriptor
import java.io.FileOutputStream
import java.io.PrintStream
import java.util.Locale
import java.util.TimeZone
import kotlin.system.exitProcess

/** Bumped on any incompatible change to the request/response JSON. */
const val SCHEMA_VERSION = 1

private val prettyJson = Json { prettyPrint = true }

fun main(args: Array<String>) {
    // Determinism: upstream's format() uses the default locale ("%.4f" in CSV export),
    // and JVM time APIs use the default zone. Pin both, whatever the host says.
    Locale.setDefault(Locale.US)
    TimeZone.setDefault(TimeZone.getTimeZone("UTC"))

    // Upstream's StandardLogging prints to stdout; keep stdout for responses only.
    val out = PrintStream(FileOutputStream(FileDescriptor.out), false, Charsets.UTF_8)
    System.setOut(System.err)

    val single = args.contains("--single")
    val pretty = args.contains("--pretty")
    val unknown = args.filter { it !in setOf("--single", "--pretty") }
    if (unknown.isNotEmpty() || args.contains("--help")) {
        System.err.println("usage: oracle-kotlin [--single | --pretty] < requests.jsonl")
        exitProcess(if (args.contains("--help")) 0 else 2)
    }

    val input = System.`in`.bufferedReader(Charsets.UTF_8)
    if (single || pretty) {
        val response = handle(input.readText())
        out.println(if (pretty) prettyJson.encodeToString(JsonElement.serializer(), response) else response.toString())
        out.flush()
        return
    }
    while (true) {
        val line = input.readLine() ?: break
        if (line.isBlank()) continue
        out.println(handle(line).toString())
        out.flush()
    }
}

/** Handles one request; never throws (failures become `ok: false` responses). */
fun handle(text: String): JsonObject {
    var id: JsonElement? = null
    var op = "compute"
    return try {
        val request = Json.parseToJsonElement(text).jsonObject
        id = request["id"]?.takeIf { it !is JsonNull }
        op = request["op"]?.let { (it as JsonPrimitive).content } ?: "compute"
        val payload = when (op) {
            "info" -> info()
            "compute" -> compute(Scenario.parse(request))
            "csvExport" -> csvExport(Scenario.parse(request))
            "dbExport" -> dbExport(Scenario.parse(request))
            "dbImport" -> dbImport(Scenario.parse(request))
            "dbDump" -> dbDump(Scenario.parse(request, needsToday = false))
            else -> throw IllegalArgumentException("unknown op: $op")
        }
        buildJsonObject {
            id?.let { put("id", it) }
            put("op", op)
            put("ok", true)
            put(op, payload)
        }
    } catch (e: Throwable) {
        buildJsonObject {
            id?.let { put("id", it) }
            put("op", op)
            put("ok", false)
            put("error", describe(e))
        }
    }
}

private fun info(): JsonObject = buildJsonObject {
    put("schemaVersion", SCHEMA_VERSION)
    put("javaVersion", System.getProperty("java.version"))
    put("kotlinVersion", KotlinVersion.CURRENT.toString())
}

private fun describe(e: Throwable): String {
    val frames = e.stackTrace.take(8).joinToString("") { "\n    at $it" }
    val cause = e.cause?.let { "\ncaused by: $it" } ?: ""
    return "$e$frames$cause"
}
