package com.idanreed.habits

import com.novi.serde.Bytes
import java.io.File
import kotlin.reflect.KClass
import kotlin.reflect.KType
import kotlin.reflect.full.primaryConstructor
import kotlin.reflect.full.starProjectedType
import kotlin.reflect.full.withNullability
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.float
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long

/**
 * Decodes the core's serde JSON fixtures (the JSON files in `fixtures/viewmodels`) into
 * the facet-generated Kotlin types, by reflection over their constructors.
 * The generated types only speak bincode; serde's JSON conventions are:
 * snake_case fields, externally tagged enums (`"Unit"`, `{"Variant": …}`,
 * newtype variants holding their value directly), `null` for `None`.
 */
object FixtureJson {
    /** `fixtures/viewmodels`, passed in by Gradle (`habits.fixtures`). */
    val dir: File = File(requireNotNull(System.getProperty("habits.fixtures")) { "habits.fixtures is not set" })

    fun fixtures(vararg prefixes: String): List<String> =
        dir.listFiles().orEmpty()
            .map { it.name.removeSuffix(".json") }
            .filter { name -> prefixes.any { name.startsWith("${it}__") } }
            .sorted()

    inline fun <reified T : Any> load(name: String): T = decode(File(dir, "$name.json").readText(), T::class) as T

    fun decode(text: String, cls: KClass<*>): Any? = decode(Json.parseToJsonElement(text), cls.starProjectedType.withNullability(true))

    fun decode(element: JsonElement, type: KType): Any? {
        if (element is JsonNull) {
            require(type.isMarkedNullable) { "null for non-null $type" }
            return null
        }
        val cls = type.classifier as KClass<*>
        return when (cls) {
            String::class -> element.jsonPrimitive.content
            Boolean::class -> element.jsonPrimitive.boolean
            Int::class -> element.jsonPrimitive.int
            Long::class -> element.jsonPrimitive.long
            Short::class -> element.jsonPrimitive.int.toShort()
            Byte::class -> element.jsonPrimitive.int.toByte()
            UInt::class -> element.jsonPrimitive.long.toUInt()
            ULong::class -> element.jsonPrimitive.content.toULong()
            UShort::class -> element.jsonPrimitive.int.toUShort()
            UByte::class -> element.jsonPrimitive.int.toUByte()
            Float::class -> element.jsonPrimitive.float
            Double::class -> element.jsonPrimitive.double
            List::class -> element.jsonArray.map { decode(it, type.arguments.single().type!!) }
            Bytes::class -> Bytes(element.jsonArray.map { it.jsonPrimitive.int.toByte() }.toByteArray())
            else ->
                when {
                    cls.java.isEnum -> enumConstant(cls, element.jsonPrimitive.content)
                    cls.isSealed -> sealed(cls, element)
                    cls.isData -> struct(cls, element as JsonObject)
                    else -> error("can't decode $cls")
                }
        }
    }

    private fun enumConstant(cls: KClass<*>, name: String): Any {
        val wanted = normalize(name)
        return cls.java.enumConstants.first { normalize((it as Enum<*>).name) == wanted }
    }

    private fun normalize(name: String) = name.replace("_", "").uppercase()

    private fun sealed(cls: KClass<*>, element: JsonElement): Any {
        val (name, payload) =
            when (element) {
                is JsonPrimitive -> element.content to null
                is JsonObject -> element.entries.single().let { it.key to it.value }
                is JsonArray -> error("an array for enum $cls")
            }
        val variant = cls.sealedSubclasses.firstOrNull { it.simpleName == name } ?: error("no variant $name in $cls")
        variant.objectInstance?.let { return it }
        val ctor = variant.primaryConstructor!!
        val params = ctor.parameters
        // A newtype variant (`Habit(HabitRowVm)`) is generated with one `value` field.
        if (params.size == 1 && params[0].name == "value" && !(payload is JsonObject && payload.containsKey("value"))) {
            return ctor.call(decode(payload!!, params[0].type))
        }
        return struct(variant, payload as JsonObject)
    }

    private fun struct(cls: KClass<*>, obj: JsonObject): Any {
        val ctor = cls.primaryConstructor ?: error("$cls has no primary constructor")
        val args =
            ctor.parameters.mapNotNull { p ->
                val key = snake(p.name!!)
                when {
                    obj.containsKey(key) -> p to decode(obj.getValue(key), p.type)
                    p.type.isMarkedNullable -> p to null
                    p.isOptional -> null
                    else -> error("$cls: missing field $key")
                }
            }.toMap()
        val unknown = obj.keys - ctor.parameters.map { snake(it.name!!) }.toSet()
        require(unknown.isEmpty()) { "$cls: fields $unknown are not in the generated type" }
        return ctor.callBy(args)
    }

    /** Kotlin's camelCase back to serde's snake_case (`is24Hour` → `is_24_hour`). */
    fun snake(name: String): String =
        buildString {
            name.forEachIndexed { i, c ->
                val prev = if (i > 0) name[i - 1] else null
                when {
                    c.isUpperCase() -> append('_').append(c.lowercaseChar())
                    c.isDigit() && prev != null && !prev.isDigit() -> append('_').append(c)
                    else -> append(c)
                }
            }
        }
}
