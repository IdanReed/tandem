package com.idanreed.habits.testing

import java.io.File
import kotlin.reflect.KClass
import kotlin.reflect.KType
import kotlin.reflect.full.primaryConstructor
import kotlin.reflect.typeOf
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/**
 * Loads `fixtures/viewmodels/<name>.json` (serde JSON of the core's view
 * models) into the facet-generated Kotlin types.
 *
 * The generated classes only speak bincode, so this maps serde's JSON shape
 * onto them by reflection: structs are objects with snake_case keys (the
 * Kotlin properties are their camelCase), unit-only enums are strings
 * (`"On"` → `SquareState.ON`), other enums are `"Unit"` or `{"Variant":
 * payload}` with `value` holding a newtype payload, `Option` is `null`.
 */
object Fixtures {
    val dir: File =
        File(
            System.getProperty("habits.fixtures")
                ?: error("habits.fixtures is not set (the Gradle test task sets it)"),
        )

    /** Fixture names (no extension) starting with `prefix`, sorted. */
    fun names(prefix: String): List<String> =
        dir.listFiles { f -> f.name.startsWith(prefix) && f.name.endsWith(".json") }
            .orEmpty()
            .map { it.name.removeSuffix(".json") }
            .sorted()

    inline fun <reified T> load(name: String): T = load(name, typeOf<T>()) as T

    fun load(name: String, type: KType): Any? {
        val text = File(dir, "$name.json").readText()
        return decode(JSONTokener(text).nextValue(), type)
    }

    fun decode(json: Any?, type: KType): Any? {
        if (json == null || json == JSONObject.NULL) {
            require(type.isMarkedNullable) { "null for non-null $type" }
            return null
        }
        val cls = type.classifier as KClass<*>
        return when (cls) {
            String::class -> json as String
            Boolean::class -> json as Boolean
            Int::class -> (json as Number).toInt()
            Long::class -> (json as Number).toLong()
            Short::class -> (json as Number).toShort()
            Byte::class -> (json as Number).toByte()
            UInt::class -> (json as Number).toLong().toUInt()
            ULong::class -> (json as Number).toLong().toULong()
            UShort::class -> (json as Number).toInt().toUShort()
            UByte::class -> (json as Number).toInt().toUByte()
            Float::class -> (json as Number).toFloat()
            Double::class -> (json as Number).toDouble()
            List::class -> {
                val array = json as JSONArray
                val element = type.arguments.single().type!!
                List(array.length()) { decode(array.get(it), element) }
            }
            else ->
                when {
                    cls.java.isEnum -> enumConstant(cls, json as String)
                    cls.isSealed -> decodeVariant(cls, json)
                    else -> decodeStruct(cls, json as JSONObject)
                }
        }
    }

    private fun normalize(name: String) = name.replace("_", "").uppercase()

    private fun enumConstant(cls: KClass<*>, variant: String): Any =
        cls.java.enumConstants.orEmpty().firstOrNull { normalize((it as Enum<*>).name) == normalize(variant) }
            ?: error("no ${cls.simpleName}.$variant")

    private fun decodeVariant(cls: KClass<*>, json: Any): Any {
        val (variant, payload) =
            when (json) {
                is String -> json to null
                is JSONObject -> json.keys().asSequence().single().let { it to json.get(it) }
                else -> error("bad ${cls.simpleName} variant: $json")
            }
        val sub =
            cls.sealedSubclasses.firstOrNull { it.simpleName == variant }
                ?: error("no ${cls.simpleName}.$variant")
        sub.objectInstance?.let { return it }
        val constructor = sub.primaryConstructor!!
        val params = constructor.parameters
        // A newtype variant `V(T)` is generated as `V(val value: T)`; its JSON
        // is T itself. A struct variant `V { value }` would be `{"value": ..}`.
        val structVariant =
            payload is JSONObject &&
                (params.size != 1 || params[0].name != "value" || payload.keys().asSequence().toSet() == setOf("value"))
        return if (structVariant && payload is JSONObject) {
            decodeStruct(sub, payload)
        } else {
            constructor.call(decode(payload, params.single().type))
        }
    }

    private fun decodeStruct(cls: KClass<*>, json: JSONObject): Any {
        val byName = json.keys().asSequence().associateBy { camel(it) }
        val constructor = cls.primaryConstructor ?: error("${cls.simpleName} has no constructor")
        val args =
            constructor.parameters.associateWith { p ->
                val key = byName[p.name]
                if (key == null) {
                    require(p.type.isMarkedNullable) { "${cls.simpleName}.${p.name} missing" }
                    null
                } else {
                    decode(json.get(key), p.type)
                }
            }
        return constructor.callBy(args)
    }

    /** `is_24_hour` → `is24Hour`. */
    private fun camel(snake: String): String {
        val parts = snake.split('_')
        return parts.first() + parts.drop(1).joinToString("") { it.replaceFirstChar(Char::uppercase) }
    }
}
