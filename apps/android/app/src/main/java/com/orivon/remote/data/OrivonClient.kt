package com.orivon.remote.data

import android.content.Context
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
    val appVersion = "0.1.9"
    val defaultUpdateRepo = "farrietap202/orivon-releases"

    fun buildMediaUrl(projectId: String, kind: String): String {
        val cfg = loadPairing()
        return "${cfg.endpoint}/api/v1/projects/$projectId/media/$kind?token=${cfg.token}"
    }

    fun isPaired(): Boolean {
        val cfg = loadPairing()
        return cfg.token.isNotBlank() && cfg.endpoint.startsWith("http") && !cfg.endpoint.contains("10.0.2.2")
    }

    fun loadPairing(): PairingConfig {
        val rawRepo = prefs.getString("update_repo", defaultUpdateRepo) ?: defaultUpdateRepo
        val ghToken = prefs.getString("github_token", "") ?: ""
        // Auto-migrate legacy private repo setting to zero-auth public releases channel when no token set
        val effectiveRepo = if (rawRepo == "farrietap202/orivon" && ghToken.isBlank()) {
            prefs.edit().putString("update_repo", defaultUpdateRepo).apply()
            defaultUpdateRepo
        } else {
            rawRepo
        }
        return PairingConfig(
            endpoint = prefs.getString("endpoint", "") ?: "",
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
    ) {
        prefs.edit()
            .putString("endpoint", endpoint.trim().trimEnd('/'))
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
        val endpoint = obj.optString("endpoint", cur.endpoint)
        val token = obj.optString("token", cur.token)
        val readOnly = obj.optBoolean("read_only", false)
        val repo = obj.optString("update_repo", defaultUpdateRepo).ifBlank { defaultUpdateRepo }
        savePairing(endpoint, token, readOnly, repo, cur.githubToken)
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
        savePairing(cleanEp, token, false, repo, loadPairing().githubToken)
        loadPairing()
    }

    suspend fun getJson(path: String): JSONObject = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        if (cfg.endpoint.isBlank()) throw IllegalStateException("PC no vinculada aún")
        val conn = (URL("${cfg.endpoint}$path").openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 5000
            readTimeout = 8000
            setRequestProperty("Authorization", "Bearer ${cfg.token}")
        }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = stream?.let { BufferedReader(InputStreamReader(it)).use { r -> r.readText() } } ?: ""
        if (code !in 200..299) throw IllegalStateException("HTTP $code: $text")
        JSONObject(text)
    }

    suspend fun getArray(path: String): JSONArray = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        if (cfg.endpoint.isBlank()) throw IllegalStateException("PC no vinculada aún")
        val conn = (URL("${cfg.endpoint}$path").openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 5000
            readTimeout = 8000
            setRequestProperty("Authorization", "Bearer ${cfg.token}")
        }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = stream?.let { BufferedReader(InputStreamReader(it)).use { r -> r.readText() } } ?: ""
        if (code !in 200..299) throw IllegalStateException("HTTP $code: $text")
        JSONArray(text)
    }

    suspend fun postJson(path: String, body: JSONObject): JSONObject = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        if (cfg.endpoint.isBlank()) throw IllegalStateException("PC no vinculada aún")
        if (cfg.readOnly) {
            throw IllegalStateException("Modo solo lectura activo; desactívalo en Vincular")
        }
        val conn = (URL("${cfg.endpoint}$path").openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            doOutput = true
            connectTimeout = 6000
            readTimeout = 20000
            setRequestProperty("Authorization", "Bearer ${cfg.token}")
            setRequestProperty("Content-Type", "application/json")
        }
        OutputStreamWriter(conn.outputStream).use { it.write(body.toString()) }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = stream?.let { BufferedReader(InputStreamReader(it)).use { r -> r.readText() } } ?: ""
        if (code !in 200..299) throw IllegalStateException("HTTP $code: $text")
        JSONObject(text)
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
