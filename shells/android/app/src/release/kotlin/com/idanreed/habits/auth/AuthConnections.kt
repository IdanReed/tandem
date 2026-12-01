package com.idanreed.habits.auth

import net.openid.appauth.AppAuthConfiguration
import net.openid.appauth.connectivity.ConnectionBuilder
import net.openid.appauth.connectivity.DefaultConnectionBuilder

/** Release builds: AppAuth's defaults (https only, issuer must be https). */
object AuthConnections {
    const val ALLOWS_PLAIN_HTTP = false

    val builder: ConnectionBuilder = DefaultConnectionBuilder.INSTANCE

    val configuration: AppAuthConfiguration = AppAuthConfiguration.DEFAULT
}
