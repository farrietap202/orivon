package com.orivon.remote

import android.annotation.SuppressLint
import android.util.Log
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewClientCompat
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.delay
import org.json.JSONObject

/**
 * The isometric office, rendered by the same engine as the desktop app (assets/office/office.js,
 * built from apps/desktop/src/office). Served through WebViewAssetLoader on
 * https://appassets.androidplatform.net (file:// with a query string never loaded, which left a
 * blank dark-blue screen). Kotlin pulls GET /api/v1/office from the paired PC every 10 s and
 * pushes it into the page; JS errors are reported back instead of failing silently.
 *
 * The WebView must be MATCH_PARENT: with the default WRAP_CONTENT the page is laid out with a
 * viewport 0 px high and everything sized in % disappears. If the engine still cannot draw
 * (disabled or broken WebView), the employees are listed natively instead of a blank screen.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun OfficeView(client: OrivonClient, onSelectAgent: (String) -> Unit, onStatus: (String) -> Unit) {
    var attempt by remember { mutableIntStateOf(0) }
    key(attempt) {
        OfficeSurface(client, onSelectAgent, onStatus) { attempt++ }
    }
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun OfficeSurface(client: OrivonClient, onSelectAgent: (String) -> Unit, onStatus: (String) -> Unit, onRetry: () -> Unit) {
    var ready by remember { mutableStateOf(false) }
    var drawn by remember { mutableStateOf(false) }
    var broken by remember { mutableStateOf("") }
    var snapshot by remember { mutableStateOf<JSONObject?>(null) }
    var webView by remember { mutableStateOf<WebView?>(null) }

    Box(Modifier.fillMaxSize().background(Color(0xFF0B1026))) {
    if (broken.isBlank()) AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            val loader = WebViewAssetLoader.Builder()
                .addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(ctx))
                .build()
            WebView(ctx).apply {
                layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                settings.cacheMode = WebSettings.LOAD_NO_CACHE
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                setBackgroundColor(0xFF0B1026.toInt())
                addJavascriptInterface(object {
                    @JavascriptInterface
                    fun onSelect(id: String) {
                        if (id.isNotBlank()) onSelectAgent(id)
                    }

                    @JavascriptInterface
                    fun onDrawn(info: String) {
                        Log.i("OrivonOffice", "drawn $info")
                        drawn = true
                    }

                    @JavascriptInterface
                    fun onError(msg: String) {
                        Log.e("OrivonOffice", msg)
                        onStatus("Oficina: $msg")
                    }
                }, "OrivonBridge")
                webChromeClient = object : WebChromeClient() {
                    override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                        Log.i("OrivonOffice", "${m.message()} (${m.sourceId()}:${m.lineNumber()})")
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

                    // The page's process was killed (low memory): without this the whole app closes.
                    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                        broken = "Android cerró el visor de la oficina por falta de memoria"
                        webView = null
                        return true
                    }
                }
                loadUrl("https://appassets.androidplatform.net/assets/office/office.html")
                webView = this
            }
        },
        onRelease = { it.destroy() }
    )
    if (!drawn && broken.isBlank()) Text("Abriendo la oficina…", Modifier.align(Alignment.Center), color = Color(0xFFCBD5E1))
    if (broken.isNotBlank()) OfficeList(snapshot, broken, onSelectAgent, onRetry)
    }

    LaunchedEffect(Unit) {
        delay(15_000L)
        if (!drawn && broken.isBlank()) {
            broken = "El visor web de este teléfono no pudo dibujar la oficina. Actualiza «Android System WebView» en Play Store."
        }
    }

    LaunchedEffect(ready) {
        if (ready) webView?.evaluateJavascript("window.orivonOffice && window.orivonOffice.setLang('es')", null)
        while (true) {
            try {
                val snap = client.getJson("/api/v1/office")
                snapshot = snap
                // JSONObject.toString() is a valid JS object literal.
                webView?.evaluateJavascript("window.orivonOffice && window.orivonOffice.update($snap)", null)
            } catch (e: Exception) {
                onStatus("Oficina sin datos: ${e.message ?: "sin conexión con la PC"}")
            }
            delay(10_000L)
        }
    }
}

/** Plain list of the employees, for phones whose WebView cannot draw the office. */
@Composable
private fun OfficeList(snapshot: JSONObject?, reason: String, onSelectAgent: (String) -> Unit, onRetry: () -> Unit) {
    val arr = snapshot?.optJSONArray("agents")
    val people = if (arr == null) emptyList() else (0 until arr.length()).map { arr.getJSONObject(it) }
    LazyColumn(Modifier.fillMaxSize().padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item {
            Text(reason, color = Color(0xFFFACC15))
            Button(onClick = onRetry) { Text("Reintentar") }
        }
        items(people) { a ->
            Card(onClick = { onSelectAgent(a.optString("id")) }, modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(10.dp)) {
                    Text(a.optString("name"), fontWeight = FontWeight.Bold)
                    Text(listOf(a.optString("role"), a.optString("status")).filter { it.isNotBlank() }.joinToString(" · "))
                }
            }
        }
    }
}
