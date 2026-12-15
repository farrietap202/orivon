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
import java.net.HttpURLConnection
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
    val appVersion = "0.1.6"

    fun buildMediaUrl(projectId: String, kind: String): String {
        val cfg = loadPairing()
        return "${cfg.endpoint}/api/v1/projects/$projectId/media/$kind?token=${cfg.token}"
    }

    fun loadPairing(): PairingConfig {
        return PairingConfig(
            endpoint = prefs.getString("endpoint", "http://10.0.2.2:47821") ?: "http://10.0.2.2:47821",
            token = prefs.getString("token", "") ?: "",
            readOnly = prefs.getBoolean("read_only", true),
            updateRepo = prefs.getString("update_repo", "farrietap202/orivon") ?: "farrietap202/orivon",
            githubToken = prefs.getString("github_token", "") ?: "",
        )
    }

    fun savePairing(
        endpoint: String,
        token: String,
        readOnly: Boolean,
        updateRepo: String = "farrietap202/orivon",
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
            .putString("update_repo", updateRepo.trim().trim('/'))
            .putString("github_token", githubToken.trim())
            .apply()
    }

    fun applyQrJson(qrJson: String): PairingConfig {
        val obj = JSONObject(qrJson)
        val cur = loadPairing()
        val endpoint = obj.optString("endpoint", cur.endpoint)
        val token = obj.optString("token", cur.token)
        val readOnly = obj.optBoolean("read_only", true)
        val repo = obj.optString("update_repo", cur.updateRepo)
        savePairing(endpoint, token, readOnly, repo, cur.githubToken)
        return loadPairing()
    }

    suspend fun getJson(path: String): JSONObject = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        val conn = (URL("${cfg.endpoint}$path").openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 5000
            readTimeout = 5000
            setRequestProperty("Authorization", "Bearer ${cfg.token}")
        }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = BufferedReader(InputStreamReader(stream)).use { it.readText() }
        if (code !in 200..299) throw IllegalStateException("HTTP $code: $text")
        JSONObject(text)
    }

    suspend fun getArray(path: String): JSONArray = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        val conn = (URL("${cfg.endpoint}$path").openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 5000
            readTimeout = 5000
            setRequestProperty("Authorization", "Bearer ${cfg.token}")
        }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = BufferedReader(InputStreamReader(stream)).use { it.readText() }
        if (code !in 200..299) throw IllegalStateException("HTTP $code: $text")
        JSONArray(text)
    }

    suspend fun postJson(path: String, body: JSONObject): JSONObject = withContext(Dispatchers.IO) {
        val cfg = loadPairing()
        if (cfg.readOnly) {
            throw IllegalStateException("Read-only session enabled; write action blocked locally")
        }
        val conn = (URL("${cfg.endpoint}$path").openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            doOutput = true
            connectTimeout = 5000
            readTimeout = 5000
            setRequestProperty("Authorization", "Bearer ${cfg.token}")
            setRequestProperty("Content-Type", "application/json")
        }
        OutputStreamWriter(conn.outputStream).use { it.write(body.toString()) }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = BufferedReader(InputStreamReader(stream)).use { it.readText() }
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

        // 1. Check GitHub Releases directly first (works standalone even if Desktop PC is offline!)
        try {
            val url = URL("https://api.github.com/repos/${cfg.updateRepo}/releases/latest")
            val conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 9000
                readTimeout = 9000
                setRequestProperty("Accept", "application/vnd.github+json")
                setRequestProperty("User-Agent", "Orivon-Android-Updater/0.1.6")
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
                            // Private GitHub repos require API asset url + Accept: application/octet-stream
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
            } else if (code != 404 || cfg.githubToken.isNotBlank()) {
                return@withContext AndroidUpdateStatus(appVersion, appVersion, false, null, null, "", "GitHub HTTP $code (${cfg.updateRepo})")
            }
        } catch (_: Exception) {
            // Fall through to paired desktop check if direct GitHub failed
        }

        // 2. Fallback: ask paired Orivon Desktop (uses Desktop's stored GitHub token if configured)
        try {
            if (cfg.token.isNotBlank()) {
                val res = getJson("/api/v1/updates/check?platform=android")
                if (res.optString("error", "").isBlank()) {
                    return@withContext AndroidUpdateStatus(
                        currentVersion = appVersion,
                        latestVersion = res.optString("latest_version", appVersion),
                        updateAvailable = isNewer(appVersion, res.optString("latest_version", appVersion)),
                        assetName = res.optString("asset_name").ifBlank { null },
                        downloadUrl = res.optString("download_url").ifBlank { null },
                        notes = res.optString("release_notes", ""),
                        error = null,
                    )
                }
                return@withContext AndroidUpdateStatus(appVersion, appVersion, false, null, null, "", res.optString("error"))
            }
        } catch (_: Exception) {}

        AndroidUpdateStatus(
            appVersion,
            appVersion,
            false,
            null,
            null,
            "",
            "Repo privado (${cfg.updateRepo}): pega un GitHub Token (permiso Contents: Read) arriba para buscar/descargar actualizaciones.",
        )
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
        // Never forward GitHub Authorization header across S3/Azure 302 redirects
        val firstConn = (URL(downloadUrl).openConnection() as HttpURLConnection).apply {
            instanceFollowRedirects = false
            connectTimeout = 15000
            readTimeout = 60000
            setRequestProperty("User-Agent", "Orivon-Android-Updater/0.1.6")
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
                ?: throw IllegalStateException("Redirect missing Location header")
            firstConn.disconnect()
            (URL(loc).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = true
                connectTimeout = 15000
                readTimeout = 90000
                setRequestProperty("User-Agent", "Orivon-Android-Updater/0.1.6")
            }
        } else {
            firstConn
        }

        val finalCode = finalConn.responseCode
        if (finalCode !in 200..299) {
            throw IllegalStateException("APK download failed HTTP $finalCode")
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
        "Descargado (${outFile.length()} bytes) -> Instalador de Android abierto"
    }
}
