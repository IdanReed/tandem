package com.idanreed.habits.e2e

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * A minimal browser for the sign-in e2e (docs/dev-oidc.md, "The browser
 * leg"): it loads the authorize URL without following redirects, and hands
 * the `Location` (`com.idanreed.habits:/oauth2redirect?code=…&state=…`) to
 * whoever handles it, which is AppAuth's redirect receiver in the app.
 * dev-oidc answers a `login_hint` request with that redirect immediately, so
 * no page is ever shown. Lives in the test APK and runs in its process.
 */
class TestBrowserActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val url = intent.data?.toString()
        if (url == null) {
            finish()
            return
        }
        thread {
            val location =
                runCatching {
                    val connection = URL(url).openConnection() as HttpURLConnection
                    connection.instanceFollowRedirects = false
                    try {
                        connection.responseCode
                        connection.getHeaderField("Location")
                    } finally {
                        connection.disconnect()
                    }
                }.onFailure { Log.e(TAG, "GET $url failed", it) }.getOrNull()
            runOnUiThread {
                if (location != null) {
                    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(location)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } else {
                    Log.e(TAG, "no redirect from $url")
                }
                finish()
            }
        }
    }

    private companion object {
        const val TAG = "TestBrowser"
    }
}
