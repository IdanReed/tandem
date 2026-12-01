package com.idanreed.habits.effects

import com.idanreed.habits.shared.HttpError
import com.idanreed.habits.shared.HttpHeader
import com.idanreed.habits.shared.HttpRequest
import com.idanreed.habits.shared.HttpResponse
import com.idanreed.habits.shared.HttpResult
import com.novi.serde.Bytes
import java.io.IOException
import java.io.InterruptedIOException
import java.net.SocketTimeoutException
import java.util.concurrent.TimeUnit
import okhttp3.Call
import okhttp3.Callback
import okhttp3.Headers
import okhttp3.MediaType.Companion.toMediaTypeOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response

/**
 * crux_http requests over OkHttp (sync POSTs, token refreshes). Every
 * response, whatever its status, is `HttpResult.Ok`: the core reads the
 * status itself (401 → refresh, 400 → shown, 5xx → back off). Only
 * transport failures are `Err`.
 */
class HttpEffects(
    private val client: OkHttpClient =
        OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .writeTimeout(30, TimeUnit.SECONDS)
            .followRedirects(false)
            .build(),
) {
    fun handle(op: HttpRequest, resolve: (ByteArray) -> Unit) {
        val request =
            try {
                build(op)
            } catch (e: IllegalArgumentException) {
                resolve(HttpResult.Err(HttpError.Url(e.message ?: op.url)).bincodeSerialize())
                return
            }
        client.newCall(request).enqueue(
            object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    val error =
                        when (e) {
                            is SocketTimeoutException -> HttpError.Timeout
                            is InterruptedIOException -> HttpError.Timeout
                            else -> HttpError.Io(e.message ?: e.javaClass.simpleName)
                        }
                    resolve(HttpResult.Err(error).bincodeSerialize())
                }

                override fun onResponse(call: Call, response: Response) {
                    val result =
                        try {
                            response.use { HttpResult.Ok(toResponse(it)) }
                        } catch (e: IOException) {
                            HttpResult.Err(HttpError.Io(e.message ?: e.javaClass.simpleName))
                        }
                    resolve(result.bincodeSerialize())
                }
            },
        )
    }

    companion object {
        private val BODY_METHODS = setOf("POST", "PUT", "PATCH")

        fun build(op: HttpRequest): Request {
            val headers = Headers.Builder()
            for (h in op.headers) headers.add(h.name, h.value)
            val built = headers.build()
            val method = op.method.uppercase()
            val content = op.body.content
            val body =
                when {
                    content.isNotEmpty() -> content.toRequestBody(built["Content-Type"]?.toMediaTypeOrNull())
                    method in BODY_METHODS -> ByteArray(0).toRequestBody(null)
                    else -> null
                }
            return Request.Builder().url(op.url).headers(built).method(method, body).build()
        }

        fun toResponse(response: Response): HttpResponse =
            HttpResponse(
                status = response.code.toUShort(),
                headers = response.headers.map { (name, value) -> HttpHeader(name, value) },
                body = Bytes(response.body.bytes()),
            )
    }
}
