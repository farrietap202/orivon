package com.orivon.remote.data

import android.content.Context
import com.orivon.remote.BuildConfig
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.io.OutputStreamWriter
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.URL

data class PairingConfig(
    val endpoint: String,
    val remoteEndpoint: String,
    val token: String,
    val readOnly: Boolean,
    val updateRepo: String,
    val githubToken: String,
)

data class AndroidUpdateStatus(
    val currentVersion: String,
    val latestVersion: String,
    val updateAvailable: Boolean,
    val assetName: String?,
    val downloadUrl: String?,
    val notes: String,
    val error: String?,
)

class OrivonClient(private val context: Context) {
    private val prefs = context.getSharedPreferences("orivon_remote_prefs", Context.MODE_PRIVATE)
    val appVersion: String = BuildConfig.VERSION_NAME
    val defaultUpdateRepo = "farrietap202/orivon-releases"
    @Volatile var lastActiveRoute: String = ""

    fun activeEndpoint(): String {
        val cfg = loadPairing()
        if (lastActiveRoute.startsWith("http")) return lastActiveRoute
        return cfg.endpoint.ifBlank { cfg.remoteEndpoint }
    }

    fun buildMediaUrl(projectId: String, kind: String): String {
        val cfg = loadPairing()
        val base = activeEndpoint()
        return "$base/api/v1/projects/$projectId/media/$kind?token=${cfg.token}"
    }

    fun isPaired(): Boolean {
        val cfg = loadPairing()
        val anyUrl = cfg.endpoint.startsWith("http") || cfg.remoteEndpoint.startsWith("https://")
        return cfg.token.isNotBlank() && anyUrl && !cfg.endpoint.contains("10.0.2.2")
    }

    fun loadPairing(): PairingConfig {
        val rawRepo = prefs.getString("update_repo", defaultUpdateRepo) ?: defaultUpdateRepo
        val ghToken = prefs.getString("github_token", "") ?: ""
        val effectiveRepo = if (rawRepo == "farrietap202/orivon" && ghToken.isBlank()) {
            prefs.edit().putString("update_repo", defaultUpdateRepo).apply()
            defaultUpdateRepo
        } else {
            rawRepo
        }
        return PairingConfig(
            endpoint = prefs.getString("endpoint", "") ?: "",
            remoteEndpoint = prefs.getString("remote_endpoint", "") ?: "",
            token = prefs.getString("token", "") ?: "",
            readOnly = prefs.getBoolean("read_only", false),
            updateRepo = effectiveRepo,
            githubToken = ghToken,
        )
    }

    fun savePairing(
        endpoint: String,
        token: String,
        readOnly: Boolean,
        updateRepo: String = defaultUpdateRepo,
        githubToken: String = "",
        remoteEndpoint: String? = null,
    ) {
        val cleanEp = endpoint.trim().trimEnd('/')
        val curRemote = prefs.getString("remote_endpoint", "") ?: ""
        val cleanRemote = (remoteEndpoint ?: if (cleanEp.startsWith("https://")) cleanEp else curRemote).trim().trimEnd('/')
        prefs.edit()
            .putString("endpoint", cleanEp)
            .putString("remote_endpoint", cleanRemote)
            .putString("token", token.trim())
            .putBoolean("read_only", readOnly)
            .putString("update_repo", updateRepo.trim().trim('/'))
            .putString("github_token", githubToken.trim())
            .apply()
    }

    fun saveUpdateConfig(updateRepo: String, githubToken: String) {
        prefs.edit()
            .putString("update_repo", updateRepo.trim().trim('/').ifBlank { defaultUpdateRepo })
            .putString("github_token", githubToken.trim())
            .apply()
    }

    fun applyQrJson(qrJson: String): PairingConfig {
        val obj = JSONObject(qrJson)
        val cur = loadPairing()
        val lanEp = obj.optString("lan_endpoint", "").ifBlank { obj.optString("endpoint", cur.endpoint) }
        val remEp = obj.optString("remote_endpoint", "").ifBlank {
            val ep = obj.optString("endpoint", "")
            if (ep.startsWith("https://")) ep else cur.remoteEndpoint
        }
        val token = obj.optString("token", cur.token)
        val readOnly = obj.optBoolean("read_only", false)
        val repo = obj.optString("update_repo", defaultUpdateRepo).ifBlank { defaultUpdateRepo }
        savePairing(lanEp, token, readOnly, repo, cur.githubToken, remEp)
        return loadPairing()
    }

    /**
     * Broadcasts a lightweight UDP probe on LAN port 47822 to auto-discover Orivon Desktop on the same Wi-Fi.
     */
    suspend fun discoverLanServer(): String? = withContext(Dispatchers.IO) {
        var sock: DatagramSocket? = null
        try {
            sock = DatagramSocket().apply {
                broadcast = true
                soTimeout = 2500
            }
            val msg = "ORIVON_DISCOVER".toByteArray(Charsets.UTF_8)
            val pkt = DatagramPacket(msg, msg.size, InetAddress.getByName("255.255.255.255"), 47822)
            sock.send(pkt)
            val buf = ByteArray(512)
            val respPkt = DatagramPacket(buf, buf.size)
            sock.receive(respPkt)
            val payload = String(respPkt.data, 0, respPkt.length, Charsets.UTF_8)
            val obj = JSONObject(payload)
            val ep = obj.optString("endpoint", "")
            if (ep.startsWith("http")) ep else "http://${respPkt.address.hostAddress}:47821"
        } catch (_: Exception) {
            null
        } finally {
            sock?.close()
        }
    }

    /**
     * Exchanges a 6-digit single-use pairing PIN displayed on Orivon Desktop for a persistent Android CEO session token.
     */
    suspend fun redeemPairingPin(endpointInput: String, pin: String): PairingConfig = withContext(Dispatchers.IO) {
        val cleanEp = endpointInput.trim().trimEnd('/').let {
            if (it.startsWith("http://") || it.startsWith("https://")) it else "http://$it"
        }
        val body = JSONObject()
            .put("pin", pin.trim().replace("-", "").replace(" ", ""))
            .put("device_name", "Android ${Build.MODEL}")
        val conn = (URL("$cleanEp/api/v1/security/pair-pin/redeem").openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            doOutput = true
            connectTimeout = 6000
            readTimeout = 6000
            setRequestProperty("Content-Type", "application/json")
        }
        OutputStreamWriter(conn.outputStream).use { it.write(body.toString()) }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = stream?.let { BufferedReader(InputStreamReader(it)).use { r -> r.readText() } } ?: ""
        if (code !in 200..299) {
            val errMsg = try { JSONObject(text).optString("error", text) } catch (_: Exception) { text }
            throw IllegalStateException("No se pudo vincular (HTTP $code): $errMsg")
        }
        val json = JSONObject(text)
        val token = json.optString("token", "")
        if (token.isBlank()) throw IllegalStateException("La PC no devolvió token de sesión")
        val repo = json.optString("update_repo", defaultUpdateRepo).ifBlank { defaultUpdateRepo }
        val lanEp = json.optString("lan_endpoint", "").ifBlank { if (!cleanEp.startsWith("https://")) cleanEp else "" }
        val remEp = json.optString("remote_endpoint", "").ifBlank { if (cleanEp.startsWith("https://")) cleanEp else "" }
        savePairing(lanEp.ifBlank { cleanEp }, token, false, repo, loadPairing().githubToken, remEp)
        lastActiveRoute = cleanEp
        loadPairing()
    }

    private fun candidateEndpoints(): List<String> {
        val cfg = loadPairing()
        val list = mutableListOf<String>()
        if (lastActiveRoute.startsWith("http")) list.add(lastActiveRoute)
        if (cfg.endpoint.startsWith("http") && !list.contains(cfg.endpoint)) list.add(cfg.endpoint)
        if (cfg.remoteEndpoint.startsWith("https://") && !list.contains(cfg.remoteEndpoint)) list.add(cfg.remoteEndpoint)
        if (list.isEmpty()) throw IllegalStateException("PC no vinculada aún")
        return list
    }

    /** The computer answered, but with an error: another route would answer the same. */
    class PcError(val code: Int, message: String) : IllegalStateException(message)

    /**
     * Opens [path] on the computer by the first route that connects (Wi-Fi, then tunnel). Once a
     * route has connected an order is never sent again by another one: it would be done twice.
     */
    fun open(method: String, path: String, headers: Map<String, String> = emptyMap(), body: String? = null, readTimeoutMs: Int = 8000): HttpURLConnection {
        val cfg = loadPairing()
        var lastErr: Exception? = null
        for (base in candidateEndpoints()) {
            val conn = (URL("$base$path").openConnection() as HttpURLConnection).apply {
                requestMethod = method
                connectTimeout = if (base.startsWith("https://")) 8000 else 3500
                readTimeout = readTimeoutMs
                headers.forEach { (k, v) -> setRequestProperty(k, v) }
                setRequestProperty("Authorization", "Bearer ${cfg.token}")
                if (body != null) {
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                }
            }
            try {
                conn.connect()
            } catch (e: Exception) {
                lastErr = e
                continue
            }
            lastActiveRoute = base
            if (body != null) OutputStreamWriter(conn.outputStream).use { it.write(body) }
            return conn
        }
        throw lastErr ?: IllegalStateException("No se pudo conectar a Orivon (Wi-Fi ni Túnel Remoto)")
    }

    private fun executeHttp(method: String, path: String, body: JSONObject?): String {
        val conn = open(method, path, body = body?.toString(), readTimeoutMs = if (method == "POST") 22000 else 8000)
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = stream?.let { BufferedReader(InputStreamReader(it)).use { r -> r.readText() } } ?: ""
        if (code !in 200..299) {
            val msg = try { JSONObject(text).optString("error", "").ifBlank { "HTTP $code" } } catch (_: Exception) { "HTTP $code" }
            throw PcError(code, msg)
        }
        return text
    }

    suspend fun getJson(path: String): JSONObject = withContext(Dispatchers.IO) {
        JSONObject(executeHttp("GET", path, null))
    }

    suspend fun getArray(path: String): JSONArray = withContext(Dispatchers.IO) {
        JSONArray(executeHttp("GET", path, null))
    }

    suspend fun postJson(path: String, body: JSONObject): JSONObject = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        if (cfg.readOnly) {
            throw IllegalStateException("Modo solo lectura activo; desactívalo en Vincular")
        }
        JSONObject(executeHttp("POST", path, body))
    }

    private fun isNewer(current: String, latest: String): Boolean {
        val parse = { s: String ->
            s.trim().trimStart('v').substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }
        }
        val a = parse(current)
        val b = parse(latest)
        for (i in 0 until maxOf(a.size, b.size)) {
            val av = a.getOrElse(i) { 0 }
            val bv = b.getOrElse(i) { 0 }
            if (bv != av) return bv > av
        }
        return false
    }

    suspend fun checkUpdates(): AndroidUpdateStatus = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        try {
            val url = URL("https://api.github.com/repos/${cfg.updateRepo}/releases/latest")
            val conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 9000
                readTimeout = 9000
                setRequestProperty("Accept", "application/vnd.github+json")
                setRequestProperty("User-Agent", "Orivon-Android-Updater/$appVersion")
                if (cfg.githubToken.isNotBlank()) {
                    setRequestProperty("Authorization", "Bearer ${cfg.githubToken}")
                }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val txt = stream?.let { BufferedReader(InputStreamReader(it)).use { r -> r.readText() } } ?: ""
            if (code in 200..299) {
                val json = JSONObject(txt)
                val latest = json.optString("tag_name", appVersion).trimStart('v')
                val notes = json.optString("body", "")
                var assetName: String? = null
                var dlUrl: String? = null
                val assets = json.optJSONArray("assets")
                if (assets != null) {
                    for (i in 0 until assets.length()) {
                        val a = assets.getJSONObject(i)
                        val n = a.optString("name", "")
                        if (n.lowercase().endsWith(".apk")) {
                            assetName = n
                            dlUrl = if (cfg.githubToken.isNotBlank()) {
                                a.optString("url", "").ifBlank { a.optString("browser_download_url", "") }
                            } else {
                                a.optString("browser_download_url", "")
                            }
                            break
                        }
                    }
                }
                return@withContext AndroidUpdateStatus(appVersion, latest, isNewer(appVersion, latest), assetName, dlUrl, notes, null)
            }
            return@withContext AndroidUpdateStatus(
                appVersion,
                appVersion,
                false,
                null,
                null,
                "",
                "No se pudo comprobar actualizaciones (HTTP $code). Verifica tu conexión a Internet.",
            )
        } catch (e: Exception) {
            return@withContext AndroidUpdateStatus(
                appVersion,
                appVersion,
                false,
                null,
                null,
                "",
                "Error de red al buscar actualizaciones: ${e.message}",
            )
        }
    }

    suspend fun downloadAndTriggerApkInstall(downloadUrl: String, fileName: String): String = withContext(Dispatchers.IO) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            val permIntent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES).apply {
                data = Uri.parse("package:${context.packageName}")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(permIntent)
            return@withContext "Activa 'Instalar aplicaciones desconocidas' para Orivon CEO y vuelve a pulsar Descargar e Instalar."
        }

        val cfg = loadPairing()
        val firstConn = (URL(downloadUrl).openConnection() as HttpURLConnection).apply {
            instanceFollowRedirects = false
            connectTimeout = 15000
            readTimeout = 60000
            setRequestProperty("User-Agent", "Orivon-Android-Updater/$appVersion")
            if (downloadUrl.contains("api.github.com")) {
                setRequestProperty("Accept", "application/octet-stream")
            }
            if (cfg.githubToken.isNotBlank()) {
                setRequestProperty("Authorization", "Bearer ${cfg.githubToken}")
            }
        }

        val code1 = firstConn.responseCode
        val finalConn = if (code1 in listOf(301, 302, 303, 307, 308)) {
            val loc = firstConn.getHeaderField("Location")
                ?: throw IllegalStateException("Redirección sin destino")
            firstConn.disconnect()
            (URL(loc).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = true
                connectTimeout = 15000
                readTimeout = 90000
                setRequestProperty("User-Agent", "Orivon-Android-Updater/$appVersion")
            }
        } else {
            firstConn
        }

        val finalCode = finalConn.responseCode
        if (finalCode !in 200..299) {
            throw IllegalStateException("Error al descargar APK (HTTP $finalCode)")
        }

        val outFile = File(context.cacheDir, fileName.ifBlank { "orivon-update.apk" })
        finalConn.inputStream.use { inp ->
            outFile.outputStream().use { out -> inp.copyTo(out) }
        }
        finalConn.disconnect()

        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", outFile)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(intent)
        "Descargado (${outFile.length()} bytes) → Instalador de Android abierto"
    }
}
