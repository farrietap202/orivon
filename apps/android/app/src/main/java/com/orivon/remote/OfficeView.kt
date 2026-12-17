package com.orivon.remote

import android.annotation.SuppressLint
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewClientCompat
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.delay

/**
 * The isometric office, rendered by the same engine as the desktop app (assets/office/office.js,
 * built from apps/desktop/src/office). Served through WebViewAssetLoader on
 * https://appassets.androidplatform.net (file:// with a query string never loaded, which left a
 * blank dark-blue screen). Kotlin pulls GET /api/v1/office from the paired PC every 10 s and
 * pushes it into the page; JS errors are reported back instead of failing silently.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun OfficeView(client: OrivonClient, onSelectAgent: (String) -> Unit, onStatus: (String) -> Unit) {
    var ready by remember { mutableStateOf(false) }
    var webView by remember { mutableStateOf<WebView?>(null) }

    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            val loader = WebViewAssetLoader.Builder()
                .addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(ctx))
                .build()
            WebView(ctx).apply {
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                setBackgroundColor(0xFF0B1026.toInt())
                addJavascriptInterface(object {
                    @JavascriptInterface
                    fun onSelect(id: String) {
                        if (id.isNotBlank()) onSelectAgent(id)
                    }

                    @JavascriptInterface
                    fun onError(msg: String) {
                        onStatus("Oficina: $msg")
                    }
                }, "OrivonBridge")
                webChromeClient = object : WebChromeClient() {
                    override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                        if (m.messageLevel() == ConsoleMessage.MessageLevel.ERROR) {
                            onStatus("Oficina (JS): ${m.message()}")
                        }
                        return true
                    }
                }
                webViewClient = object : WebViewClientCompat() {
                    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                        loader.shouldInterceptRequest(request.url)

                    override fun onPageFinished(view: WebView, url: String) {
                        ready = true
                    }
                }
                loadUrl("https://appassets.androidplatform.net/assets/office/office.html")
                webView = this
            }
        },
        onRelease = { it.destroy() }
    )

    LaunchedEffect(ready) {
        if (!ready) return@LaunchedEffect
        webView?.evaluateJavascript("window.orivonOffice && window.orivonOffice.setLang('es')", null)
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
