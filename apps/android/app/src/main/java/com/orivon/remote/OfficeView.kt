package com.orivon.remote

import android.annotation.SuppressLint
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.delay

/**
 * The isometric office, rendered by the same engine as the desktop app (assets/office/office.js,
 * built from apps/desktop/src/office). Kotlin pulls GET /api/v1/office from the paired PC every
 * 10 seconds and pushes it into the page, so the office looks and behaves the same on Android.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun OfficeView(client: OrivonClient, onSelectAgent: (String) -> Unit, onStatus: (String) -> Unit) {
    var ready by remember { mutableStateOf(false) }
    var webView by remember { mutableStateOf<WebView?>(null) }

    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            WebView(ctx).apply {
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                setBackgroundColor(0xFF0B1026.toInt())
                addJavascriptInterface(object {
                    @JavascriptInterface
                    fun onSelect(id: String) {
                        if (id.isNotBlank()) onSelectAgent(id)
                    }
                }, "OrivonBridge")
                webViewClient = object : WebViewClient() {
                    override fun onPageFinished(view: WebView?, url: String?) {
                        ready = true
                    }
                }
                loadUrl("file:///android_asset/office/office.html?lang=es")
                webView = this
            }
        },
        onRelease = { it.destroy() }
    )

    LaunchedEffect(ready) {
        if (!ready) return@LaunchedEffect
        while (true) {
            try {
                val snap = client.getJson("/api/v1/office")
                // JSONObject.toString() is a valid JS object literal.
                webView?.evaluateJavascript("window.orivonOffice && window.orivonOffice.update($snap)", null)
            } catch (e: Exception) {
                onStatus("Oficina sin datos: ${e.message ?: "sin conexión con la PC"}")
            }
            delay(10_000L)
        }
    }
}
