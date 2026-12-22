package com.orivon.remote

import android.annotation.SuppressLint
import android.content.Intent
import android.util.Base64
import android.util.Log
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewClientCompat
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.ByteArrayInputStream

private const val HOST = "appassets.androidplatform.net"
private const val HOME = "https://$HOST/assets/studio/studio.html"

/**
 * The computer's own screens (calendar, novels, library, networks…), built from
 * apps/desktop/src/phone. The page asks for /pc/…; here it is taken to the paired computer with the
 * key, which the page never sees. Only the bundled page can use it: any other address opens outside.
 */
@Composable
fun StudioView(client: OrivonClient, page: String, onTab: (Int) -> Unit, onStatus: (String) -> Unit) {
    var attempt by remember { mutableIntStateOf(0) }
    key(attempt) { StudioSurface(client, page, onTab, onStatus) { attempt++ } }
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun StudioSurface(client: OrivonClient, page: String, onTab: (Int) -> Unit, onStatus: (String) -> Unit, onRetry: () -> Unit) {
    var web by remember { mutableStateOf<WebView?>(null) }
    var ready by remember { mutableStateOf(false) }
    var broken by remember { mutableStateOf("") }
    var inside by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    BackHandler {
        if (inside) web?.evaluateJavascript("location.hash='menu'", null) else onTab(0)
    }
    LaunchedEffect(page, ready) {
        if (ready) web?.evaluateJavascript("location.hash='$page'", null)
    }

    Box(Modifier.fillMaxSize().background(Color(0xFF0B0F17))) {
        if (broken.isNotBlank()) {
            Column(Modifier.align(Alignment.Center).padding(24.dp)) {
                Text(broken, color = Color(0xFFFACC15))
                Button(onClick = onRetry) { Text("Volver a abrir") }
            }
            return@Box
        }
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                val assets = WebViewAssetLoader.Builder().addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(ctx)).build()
                WebView(ctx).apply {
                    layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    settings.mediaPlaybackRequiresUserGesture = false
                    settings.allowFileAccess = false
                    settings.allowContentAccess = false
                    setBackgroundColor(0xFF0B0F17.toInt())
                    addJavascriptInterface(StudioBridge(client, this, scope, onTab) { ready = true }, "OrivonBridge")
                    webChromeClient = object : WebChromeClient() {
                        override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                            Log.i("OrivonStudio", "${m.message()} (${m.sourceId()}:${m.lineNumber()})")
                            return true
                        }
                    }
                    webViewClient = object : WebViewClientCompat() {
                        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                            val url = request.url
                            if (url.host != HOST) return null
                            if (url.path?.startsWith("/pc/api/") != true) return assets.shouldInterceptRequest(url)
                            return fromPc(client, request)
                        }

                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                            if (request.url.host == HOST) return false
                            try {
                                ctx.startActivity(Intent(Intent.ACTION_VIEW, request.url))
                            } catch (_: Exception) {
                                onStatus("No hay una app para abrir ${request.url.host}")
                            }
                            return true
                        }

                        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
                            val at = url.substringAfter('#', "")
                            inside = at != "" && at != "menu" && at != "calendar"
                        }

                        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                            broken = "Android cerró esta pantalla por falta de memoria."
                            web = null
                            return true
                        }
                    }
                    loadUrl("$HOME#$page")
                    web = this
                }
            },
            onRelease = { it.destroy() }
        )
        if (!ready) Text("Abriendo…", Modifier.align(Alignment.Center), color = Color(0xFFCBD5E1))
    }
}

/** A GET of the page (data, pictures, videos with ranges), answered by the computer. */
private fun fromPc(client: OrivonClient, request: WebResourceRequest): WebResourceResponse {
    fun answer(code: Int, reason: String, text: String) = WebResourceResponse(
        "application/json", "utf-8", code, reason, emptyMap(),
        ByteArrayInputStream(JSONObject().put("error", text).toString().toByteArray())
    )
    return try {
        val u = request.url
        // the page only carries a placeholder instead of the key
        val query = u.encodedQuery.orEmpty().split('&').filter { it.isNotBlank() && !it.startsWith("token=") } + "token=${client.loadPairing().token}"
        val path = u.encodedPath!!.removePrefix("/pc") + "?" + query.joinToString("&")
        val range = request.requestHeaders.entries.firstOrNull { it.key.equals("Range", true) }?.value
        val conn = client.open("GET", path, if (range != null) mapOf("Range" to range) else emptyMap(), readTimeoutMs = 60_000)
        val code = conn.responseCode
        val type = conn.contentType ?: "application/octet-stream"
        val headers = listOf("Content-Range", "Accept-Ranges", "Content-Length").mapNotNull { k -> conn.getHeaderField(k)?.let { k to it } }.toMap()
        val stream = (if (code in 200..299) conn.inputStream else conn.errorStream) ?: ByteArrayInputStream(ByteArray(0))
        WebResourceResponse(type.substringBefore(';').trim(), if ("json" in type) "utf-8" else null, code, conn.responseMessage?.ifBlank { null } ?: "OK", headers, stream)
    } catch (e: Exception) {
        answer(503, "Sin conexion", "Sin conexión con la PC: ${e.message ?: "revisa que Orivon esté abierto"}")
    }
}

private class StudioBridge(
    private val client: OrivonClient,
    private val web: WebView,
    private val scope: CoroutineScope,
    private val tab: (Int) -> Unit,
    private val ready: () -> Unit,
) {
    @JavascriptInterface
    fun onReady() {
        web.post { ready() }
    }

    @JavascriptInterface
    fun onError(msg: String) {
        Log.e("OrivonStudio", msg)
    }

    @JavascriptInterface
    fun openTab(n: Int) {
        web.post { tab(n) }
    }

    /** Orders to the computer. The answer goes back to window.__orivonReply. */
    @JavascriptInterface
    fun request(id: String, method: String, path: String, body: String) {
        scope.launch {
            var code = 503
            var type = "application/json"
            val bytes = withContext(Dispatchers.IO) {
                try {
                    check(path.startsWith("/api/")) { "Ruta no permitida" }
                    check(method == "POST" || method == "DELETE") { "Orden no permitida" }
                    check(!client.loadPairing().readOnly) { "Modo solo lectura activo; desactívalo en Vincular" }
                    // the AI may take minutes to think (exploring niches, preparing a voice)
                    val conn = client.open(method, path, body = body.ifBlank { null }, readTimeoutMs = 300_000)
                    code = conn.responseCode
                    type = conn.contentType ?: type
                    (if (code in 200..299) conn.inputStream else conn.errorStream)?.use { it.readBytes() } ?: ByteArray(0)
                } catch (e: Exception) {
                    JSONObject().put("error", e.message ?: "Sin conexión con la PC").toString().toByteArray()
                }
            }
            val reply = Base64.encodeToString(bytes, Base64.NO_WRAP)
            web.evaluateJavascript("window.__orivonReply(${JSONObject.quote(id)}, $code, ${JSONObject.quote(type)}, '$reply')", null)
        }
    }
}
