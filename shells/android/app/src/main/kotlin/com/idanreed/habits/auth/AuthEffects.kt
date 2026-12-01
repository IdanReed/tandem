package com.idanreed.habits.auth

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Base64
import com.idanreed.habits.BuildConfig
import com.idanreed.habits.core.UiRequest
import com.idanreed.habits.core.UiRequests
import com.idanreed.habits.shared.AuthOperation
import com.idanreed.habits.shared.AuthResult
import com.idanreed.habits.shared.AuthSession
import net.openid.appauth.AppAuthConfiguration
import net.openid.appauth.AuthorizationException
import net.openid.appauth.AuthorizationRequest
import net.openid.appauth.AuthorizationResponse
import net.openid.appauth.AuthorizationService
import net.openid.appauth.AuthorizationServiceConfiguration
import net.openid.appauth.ResponseTypeValues
import net.openid.appauth.TokenResponse
import org.json.JSONObject

/**
 * The core's `Auth` effect: the browser sign-in (Authorization Code + PKCE
 * with AppAuth), and the session in Keystore-backed storage. Token refresh is
 * the core's (it POSTs to `token_endpoint` itself and sends `Store`).
 */
class AuthEffects(
    private val context: Context,
    private val ui: UiRequests,
    private val store: SessionStore = SessionStore(context),
) {
    /**
     * Debug builds only: e2e tests pick the dev-oidc user with a `login_hint`
     * and may name the browser package to use (a test browser instead of a
     * first-run Chrome). The issuer and client id are the core's: a debug
     * build's Settings has the sign-in server (PLAN §4's debug issuer
     * override, docs/core.md).
     */
    data class TestBrowser(val loginHint: String?, val browserPackage: String? = null)

    @Volatile
    var testBrowser: TestBrowser? = null
        set(value) {
            check(BuildConfig.DEBUG) { "the test browser is debug-only" }
            field = value
        }

    private val defaultService by lazy { AuthorizationService(context, AuthConnections.configuration) }
    private var service: AuthorizationService = defaultService

    private class Pending(val config: AuthorizationServiceConfiguration, val resolve: (ByteArray) -> Unit)

    private var pending: Pending? = null

    /** The authorization request being run, for tests that drive the browser leg themselves. */
    @Volatile
    var lastAuthorizationUri: Uri? = null
        private set

    fun handle(op: AuthOperation, resolve: (ByteArray) -> Unit) {
        when (op) {
            is AuthOperation.Load -> resolve(AuthResult.Session(store.load()).bincodeSerialize())
            is AuthOperation.Store -> {
                store.save(op.session)
                resolve(AuthResult.Done.bincodeSerialize())
            }
            is AuthOperation.SignOut -> {
                store.clear()
                resolve(AuthResult.Done.bincodeSerialize())
            }
            is AuthOperation.SignIn -> signIn(op, resolve)
        }
    }

    private fun signIn(op: AuthOperation.SignIn, resolve: (ByteArray) -> Unit) {
        // A newer sign-in supersedes one whose browser never came back.
        pending?.resolve?.invoke(AuthResult.Cancelled.bincodeSerialize())
        pending = null
        val override = if (BuildConfig.DEBUG) testBrowser else null
        service =
            override?.browserPackage?.let { pkg ->
                AuthorizationService(
                    context,
                    AppAuthConfiguration.Builder()
                        .setConnectionBuilder(AuthConnections.builder)
                        .setSkipIssuerHttpsCheck(AuthConnections.ALLOWS_PLAIN_HTTP)
                        .setBrowserMatcher { it.packageName == pkg }
                        .build(),
                )
            } ?: defaultService
        AuthorizationServiceConfiguration.fetchFromIssuer(
            Uri.parse(op.issuer),
            { config, ex ->
                if (config == null) {
                    resolve(failed("discovery failed: ${ex?.errorDescription ?: ex?.message}"))
                    return@fetchFromIssuer
                }
                val request =
                    AuthorizationRequest.Builder(config, op.clientId, ResponseTypeValues.CODE, Uri.parse(op.redirectUri))
                        .setScopes(op.scopes)
                        .apply { override?.loginHint?.let { setLoginHint(it) } }
                        .build()
                val intent =
                    try {
                        service.getAuthorizationRequestIntent(request)
                    } catch (e: ActivityNotFoundException) {
                        resolve(failed("no browser: ${e.message}"))
                        return@fetchFromIssuer
                    }
                lastAuthorizationUri = request.toUri()
                pending = Pending(config, resolve)
                ui.send(UiRequest.SignIn(intent))
            },
            AuthConnections.builder,
        )
    }

    /** The activity result of [UiRequest.SignIn]'s intent. */
    fun onAuthorizationResult(resultCode: Int, data: Intent?) {
        val current = pending ?: return
        pending = null
        val response = data?.let { AuthorizationResponse.fromIntent(it) }
        val error = data?.let { AuthorizationException.fromIntent(it) }
        when {
            response != null ->
                service.performTokenRequest(response.createTokenExchangeRequest()) { tokens, ex ->
                    current.resolve(
                        if (tokens != null) {
                            session(current.config, tokens)?.let {
                                store.save(it)
                                AuthResult.Session(it).bincodeSerialize()
                            } ?: failed("the token response has no refresh token")
                        } else {
                            failed("token exchange failed: ${ex?.errorDescription ?: ex?.error ?: ex?.message}")
                        },
                    )
                }
            error == null || resultCode == Activity.RESULT_CANCELED && error.isCancel() ->
                current.resolve(AuthResult.Cancelled.bincodeSerialize())
            else -> current.resolve(failed(error.errorDescription ?: error.error ?: error.message ?: "sign-in failed"))
        }
    }

    /** The activity couldn't launch the sign-in intent. */
    fun onAuthorizationUnavailable(message: String) {
        pending?.resolve?.invoke(failed(message))
        pending = null
    }

    private fun AuthorizationException.isCancel() =
        type == AuthorizationException.TYPE_GENERAL_ERROR &&
            code == AuthorizationException.GeneralErrors.USER_CANCELED_AUTH_FLOW.code

    private fun session(config: AuthorizationServiceConfiguration, tokens: TokenResponse): AuthSession? {
        val refresh = tokens.refreshToken ?: return null
        val claims = tokens.idToken?.let(::claims) ?: JSONObject()
        return AuthSession(
            accessToken = tokens.accessToken ?: return null,
            refreshToken = refresh,
            expiresAtMs = tokens.accessTokenExpirationTime ?: (System.currentTimeMillis() + 300_000),
            tokenEndpoint = config.tokenEndpoint.toString(),
            username = claims.optString("preferred_username", claims.optString("sub", "")),
            email = claims.optString("email", ""),
        )
    }

    private fun failed(message: String) = AuthResult.Failed(message).bincodeSerialize()

    private companion object {
        /** The ID token's payload (AppAuth has already validated it). */
        fun claims(jwt: String): JSONObject? =
            runCatching {
                val payload = jwt.split('.')[1]
                JSONObject(String(Base64.decode(payload, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)))
            }.getOrNull()
    }
}
