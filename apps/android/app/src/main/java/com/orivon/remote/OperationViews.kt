package com.orivon.remote

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** "Operando · etapa" with Operate now / Stop everything / Resume — same controls as the desktop. */
@Composable
fun OperationCard(client: OrivonClient, onMsg: (String) -> Unit) {
    var st by remember { mutableStateOf<JSONObject?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(Unit) {
        while (true) {
            try {
                st = client.getJson("/api/v1/operation")
            } catch (_: Exception) {
            }
            delay(3000L)
        }
    }

    fun call(path: String, ok: String) {
        scope.launch {
            busy = true
            try {
                client.postJson(path, JSONObject())
                onMsg(ok)
                st = client.getJson("/api/v1/operation")
            } catch (e: Exception) {
                onMsg(e.message ?: "Error")
            } finally {
                busy = false
            }
        }
    }

    val s = st ?: return
    val op = s.optJSONObject("operation") ?: JSONObject()
    val stopped = s.optBoolean("emergency_stop")
    val running = op.optBoolean("running")
    val bg = when {
        stopped -> Color(0x667F1D1D)
        running -> Color(0x330E7490)
        else -> MaterialTheme.colorScheme.surface
    }
    Card(Modifier.fillMaxWidth(), colors = CardDefaults.cardColors(containerColor = bg)) {
        Column(Modifier.padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (running) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                    Spacer(Modifier.width(8.dp))
                }
                Text(
                    when {
                        stopped -> "⛔ Todo detenido"
                        running -> "Operando · ${op.optString("stage")}"
                        else -> "En espera"
                    },
                    fontWeight = FontWeight.Bold
                )
            }
            val detail = when {
                running -> listOf(op.optString("detail"), op.optString("title").let { if (it.isBlank()) "" else "«$it»" }).filter { it.isNotBlank() }.joinToString(" · ")
                else -> op.optString("last_result").let { if (it.isBlank()) "" else "Último: $it" }
            }
            if (detail.isNotBlank()) Text(detail, style = MaterialTheme.typography.bodySmall, color = Color(0xFF94A3B8))
            Spacer(Modifier.padding(4.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (stopped) {
                    Button(enabled = !busy, onClick = { call("/api/v1/operation/resume", "Operaciones reanudadas") }) { Text("▶ Reanudar") }
                } else {
                    if (!running) {
                        Button(enabled = !busy, onClick = { call("/api/v1/operation/run", "Operando: la empresa empezó a trabajar") }) { Text("▶ Operar ahora") }
                    }
                    Button(
                        enabled = !busy,
                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF991B1B)),
                        onClick = { call("/api/v1/operation/stop", "Deteniendo todo…") }
                    ) { Text("■ Detener todo") }
                }
            }
        }
    }
}

/** Publishing queue on the phone: watch the video, approve, publish now or cancel. */
@Composable
fun PublishQueueCard(client: OrivonClient, onMsg: (String) -> Unit) {
    var queue by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var tick by remember { mutableStateOf(0) }
    val scope = rememberCoroutineScope()
    val ctx = LocalContext.current

    LaunchedEffect(tick) {
        try {
            val j = client.getJson("/api/v1/publish")
            val arr = j.optJSONArray("queue")
            queue = if (arr == null) emptyList() else (0 until arr.length()).map { arr.getJSONObject(it) }
                .filter { it.optString("status") in listOf("awaiting_approval", "queued", "failed", "sent_to_inbox", "processing") }
        } catch (e: Exception) {
            onMsg("Publicación: ${e.message}")
        }
    }

    fun act(id: String, action: String, ok: String) {
        scope.launch {
            try {
                client.postJson("/api/v1/publish/$id/$action", JSONObject())
                onMsg(ok)
            } catch (e: Exception) {
                onMsg(e.message ?: "Error")
            }
            tick++
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Publicaciones (${queue.size})", fontWeight = FontWeight.Bold)
        if (queue.isEmpty()) Text("No hay publicaciones pendientes.", color = Color(0xFF94A3B8))
        for (q in queue) {
            val id = q.optString("id")
            val status = q.optString("status")
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp)) {
                    Text("${q.optString("platform").uppercase()} · ${q.optString("scheduled_local")}", style = MaterialTheme.typography.labelMedium, color = Color(0xFF22D3EE))
                    Text(q.optString("title").ifBlank { q.optString("project_title") }, fontWeight = FontWeight.Bold)
                    Text(q.optString("caption").take(160), style = MaterialTheme.typography.bodySmall)
                    val statusEs = mapOf(
                        "awaiting_approval" to "Espera tu aprobación", "queued" to "Programado", "failed" to "Falló",
                        "sent_to_inbox" to "En tu bandeja de TikTok", "processing" to "Procesando"
                    )[status] ?: status
                    Text(statusEs, style = MaterialTheme.typography.labelSmall, color = Color(0xFFFACC15))
                    if (q.optString("last_error").isNotBlank()) Text(q.optString("last_error"), style = MaterialTheme.typography.labelSmall, color = Color(0xFFF87171))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedButton(onClick = {
                            val url = client.buildMediaUrl(q.optString("project_id"), "video_9_16")
                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).setDataAndType(Uri.parse(url), "video/mp4"))
                        }) { Text("Ver") }
                        if (status == "awaiting_approval") Button(onClick = { act(id, "approve", "Aprobado") }) { Text("Aprobar") }
                        if (status in listOf("awaiting_approval", "queued", "failed")) {
                            OutlinedButton(onClick = { act(id, "now", "Publicando ahora…") }) { Text("Ya") }
                            OutlinedButton(onClick = { act(id, "cancel", "Cancelado") }) { Text("✕") }
                        }
                        if (status == "failed") OutlinedButton(onClick = { act(id, "retry", "Reintento programado") }) { Text("Reintentar") }
                    }
                }
            }
        }
    }
}
