package com.orivon.remote.data

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.OutputStreamWriter
import java.net.HttpURLConnection
import java.net.URL

data class PairingConfig(
    val endpoint: String,
    val token: String,
    val readOnly: Boolean,
)

class OrivonClient(context: Context) {
    private val prefs = context.getSharedPreferences("orivon_remote_prefs", Context.MODE_PRIVATE)

    fun loadPairing(): PairingConfig {
        return PairingConfig(
            endpoint = prefs.getString("endpoint", "http://10.0.2.2:47821") ?: "http://10.0.2.2:47821",
            token = prefs.getString("token", "") ?: "",
            readOnly = prefs.getBoolean("read_only", true),
        )
    }

    fun savePairing(endpoint: String, token: String, readOnly: Boolean) {
        prefs.edit()
            .putString("endpoint", endpoint.trim().trimEnd('/'))
            .putString("token", token.trim())
            .putBoolean("read_only", readOnly)
            .apply()
    }

    fun applyQrJson(qrJson: String): PairingConfig {
        val obj = JSONObject(qrJson)
        val endpoint = obj.optString("endpoint", "http://10.0.2.2:47821")
        val token = obj.optString("token", "")
        val readOnly = obj.optBoolean("read_only", true)
        savePairing(endpoint, token, readOnly)
        return PairingConfig(endpoint, token, readOnly)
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
}
