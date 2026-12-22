package com.orivon.remote

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.clickable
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
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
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
                else -> listOf(
                    if (stopped) "" else s.optString("waiting_reason"),
                    op.optString("last_result").let { if (it.isBlank()) "" else "Último: $it" }
                ).filter { it.isNotBlank() }.joinToString("\n")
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
                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF991B1B), contentColor = Color.White),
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
                .filter { it.optString("status") in listOf("awaiting_approval", "queued", "failed", "sent_to_inbox", "scheduled_external", "processing") }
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
                        "sent_to_inbox" to "En tu bandeja de TikTok", "scheduled_external" to "En el calendario de la red", "processing" to "Procesando"
                    )[status] ?: status
                    Text(statusEs, style = MaterialTheme.typography.labelSmall, color = Color(0xFFFACC15))
                    if (q.optString("last_error").isNotBlank()) Text(q.optString("last_error"), style = MaterialTheme.typography.labelSmall, color = Color(0xFFF87171))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedButton(onClick = {
                            val url = client.buildMediaUrl(q.optString("project_id"), "video")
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

/** "Modo prueba" on the phone: start/stop and the niche the team is testing. */
@Composable
fun TestModeCard(client: OrivonClient, onMsg: (String) -> Unit) {
    var st by remember { mutableStateOf<JSONObject?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(Unit) {
        while (true) {
            try {
                st = client.getJson("/api/v1/testmode")
            } catch (_: Exception) {
            }
            delay(4000L)
        }
    }

    fun call(path: String, ok: String) {
        scope.launch {
            busy = true
            try {
                client.postJson(path, JSONObject())
                onMsg(ok)
                st = client.getJson("/api/v1/testmode")
            } catch (e: Exception) {
                onMsg(e.message ?: "Error")
            } finally {
                busy = false
            }
        }
    }

    val s = st ?: return
    val tm = s.optJSONObject("testmode") ?: JSONObject()
    val op = s.optJSONObject("operation") ?: JSONObject()
    val active = tm.optBoolean("active")
    Card(
        Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = if (active) Color(0x3338BDF8) else MaterialTheme.colorScheme.surface)
    ) {
        Column(Modifier.padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (active) {
                    CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                    Spacer(Modifier.width(8.dp))
                }
                Text(if (active) "🧪 Ejecutando modo prueba · ronda ${tm.optInt("round")}" else "🧪 Modo prueba", fontWeight = FontWeight.Bold)
            }
            if (active && tm.optString("niche").isNotBlank()) Text("Nicho: ${tm.optString("niche")}", style = MaterialTheme.typography.bodySmall)
            if (active && op.optBoolean("running")) {
                Text("${op.optString("stage")} — ${op.optString("detail")}", style = MaterialTheme.typography.bodySmall, color = Color(0xFF94A3B8))
            }
            if (!active) Text("Entrena a la IA con tus videos de referencia. No publica nada.", style = MaterialTheme.typography.bodySmall, color = Color(0xFF94A3B8))
            val skill = s.optJSONObject("skill")
            if (skill != null) {
                val cand = skill.optJSONObject("candidate")
                val extra = if (cand != null) " · probando r${cand.optInt("rev")} (${cand.optInt("runs")}/3)" else ""
                Text("📘 Skill: ${skill.optString("name")} v${skill.optString("version")}$extra", style = MaterialTheme.typography.bodySmall)
            }
            val last = tm.optString("last_message")
            if (last.isNotBlank()) Text(last, style = MaterialTheme.typography.labelSmall, color = Color(0xFF94A3B8))
            Spacer(Modifier.padding(4.dp))
            if (active) {
                Button(
                    enabled = !busy,
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF991B1B), contentColor = Color.White),
                    onClick = { call("/api/v1/testmode/stop", "Deteniendo el modo prueba…") }
                ) { Text("■ Detener modo prueba") }
            } else {
                Button(enabled = !busy, onClick = { call("/api/v1/testmode/start", "Modo prueba en marcha") }) { Text("🧪 Modo prueba") }
            }
        }
    }
}

/** Episodes waiting for the owner's 1–5 stars (test and real), with video and an optional comment. */
@Composable
fun RateEpisodesCard(client: OrivonClient, onMsg: (String) -> Unit) {
    var eps by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var tick by remember { mutableStateOf(0) }
    val scope = rememberCoroutineScope()
    val ctx = LocalContext.current

    LaunchedEffect(tick) {
        try {
            val j = client.getJson("/api/v1/episodes?limit=25")
            val arr = j.optJSONArray("episodes")
            eps = if (arr == null) emptyList() else (0 until arr.length()).map { arr.getJSONObject(it) }.filter { it.optBoolean("has_video") }
        } catch (e: Exception) {
            onMsg("Episodios: ${e.message}")
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val pending = eps.count { it.isNull("stars") }
        Text("Calificar episodios ($pending sin calificar)", fontWeight = FontWeight.Bold)
        if (eps.isEmpty()) Text("Todavía no hay episodios.", color = Color(0xFF94A3B8))
        for (e in eps) {
            val id = e.optString("id")
            var note by remember(id) { mutableStateOf(e.optString("note")) }
            val stars = if (e.isNull("stars")) 0 else e.optInt("stars")
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp)) {
                    Text((if (e.optBoolean("demo")) "🧪 Prueba · " else "") + e.optString("niche"), style = MaterialTheme.typography.labelMedium, color = Color(0xFF22D3EE))
                    Text(e.optString("title"), fontWeight = FontWeight.Bold)
                    val audit = if (e.isNull("audit")) "—" else "%.0f".format(e.optDouble("audit"))
                    val qa = if (e.isNull("qa")) "—" else "%.0f".format(e.optDouble("qa"))
                    Text("Auditores $audit · QA $qa", style = MaterialTheme.typography.bodySmall, color = Color(0xFF94A3B8))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        OutlinedButton(onClick = {
                            val url = client.buildMediaUrl(id, "video")
                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).setDataAndType(Uri.parse(url), "video/mp4"))
                        }) { Text("▶ Ver") }
                        Spacer(Modifier.width(6.dp))
                        for (n in 1..5) {
                            Text(
                                "★",
                                color = if (n <= stars) Color(0xFFFBBF24) else Color(0xFF475569),
                                style = MaterialTheme.typography.headlineSmall,
                                modifier = Modifier
                                    .padding(horizontal = 2.dp)
                                    .clickable {
                                        scope.launch {
                                            try {
                                                client.postJson("/api/v1/episodes/$id/rate", JSONObject().put("stars", n).put("note", note))
                                                onMsg("Calificación guardada: $n★")
                                            } catch (ex: Exception) {
                                                onMsg(ex.message ?: "Error")
                                            }
                                            tick++
                                        }
                                    }
                            )
                        }
                    }
                    OutlinedTextField(
                        value = note,
                        onValueChange = { note = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = { Text("Qué te gustó o qué cambiarías") },
                        maxLines = 4
                    )
                    if (stars > 0 && note.isNotBlank() && note.trim() != e.optString("note").trim()) {
                        OutlinedButton(onClick = {
                            scope.launch {
                                try {
                                    client.postJson("/api/v1/episodes/$id/rate", JSONObject().put("stars", stars).put("note", note.trim()))
                                    onMsg("Comentario enviado: la IA lo convierte en cambios")
                                } catch (ex: Exception) {
                                    onMsg(ex.message ?: "Error")
                                }
                                tick++
                            }
                        }) { Text("Enviar comentario") }
                    } else if (stars == 0 && note.isNotBlank()) {
                        Text("Toca las estrellas para enviarlo", style = MaterialTheme.typography.labelSmall, color = Color(0xFF94A3B8))
                    }
                }
            }
        }
    }
}

/** The owner's voice, whose turn it is among the skills, and what the company learned lately. */
@Composable
fun CompanyControlsCard(client: OrivonClient, onMsg: (String) -> Unit) {
    var voice by remember { mutableStateOf<JSONObject?>(null) }
    var skills by remember { mutableStateOf<JSONObject?>(null) }
    var learned by remember { mutableStateOf<JSONObject?>(null) }
    var tick by remember { mutableStateOf(0) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(tick) {
        while (true) {
            // an older PC version does not have some of these: each one is optional
            try { voice = client.getJson("/api/v1/voiceclone") } catch (_: Exception) {}
            try { skills = client.getJson("/api/v1/skills") } catch (_: Exception) {}
            try { learned = client.getJson("/api/v1/learning") } catch (_: Exception) {}
            delay(15000L)
        }
    }

    fun post(path: String, body: JSONObject, ok: String) {
        scope.launch {
            try {
                client.postJson(path, body)
                onMsg(ok)
            } catch (e: Exception) {
                onMsg(e.message ?: "Error")
            }
            tick++
        }
    }

    val muted = Color(0xFF94A3B8)
    val v = voice
    val s = skills
    val l = learned
    if (v == null && s == null && l == null) return
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (v != null) {
                val ready = v.optBoolean("engine_ready") && v.optBoolean("reference_ready")
                val on = ready && v.optString("tts_engine") == "clone"
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("🎙️ Mi voz en los videos", fontWeight = FontWeight.Bold)
                        Text(
                            if (on) "Activada" else if (ready) "Desactivada: narra la voz local" else "Se graba e instala en la PC: Calidad de video → Tu voz",
                            style = MaterialTheme.typography.bodySmall,
                            color = muted
                        )
                    }
                    Switch(checked = on, enabled = ready, onCheckedChange = { x ->
                        post("/api/v1/voiceclone/enable", JSONObject().put("enabled", x), if (x) "Los videos usarán tu voz" else "Tu voz quedó desactivada")
                    })
                }
            }
            if (s != null && s.has("mode")) {
                val rotate = s.optString("mode") == "rotate"
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("🔁 Skills por turnos", fontWeight = FontWeight.Bold)
                        Text(
                            if (rotate) "Próximo video: ${s.optString("next")}" else "Siempre la skill principal",
                            style = MaterialTheme.typography.bodySmall,
                            color = muted
                        )
                    }
                    Switch(checked = rotate, onCheckedChange = { x ->
                        post("/api/v1/skills/mode", JSONObject().put("mode", if (x) "rotate" else "fixed"), if (x) "Las skills se turnan" else "Solo la skill principal")
                    })
                }
            }
            val changes = l?.optJSONArray("changes")
            if (l != null && changes != null) {
                Text("🧠 Lo último que aprendió", fontWeight = FontWeight.Bold)
                val waiting = l.optInt("pending_comments")
                if (waiting > 0) Text("$waiting comentarios tuyos por leer", style = MaterialTheme.typography.bodySmall, color = Color(0xFFFBBF24))
                if (changes.length() == 0) Text("Califica un video y deja un comentario: aquí verás qué cambia.", style = MaterialTheme.typography.bodySmall, color = muted)
                for (i in 0 until minOf(4, changes.length())) {
                    val c = changes.getJSONObject(i)
                    val state = when (c.optString("status")) {
                        "active" -> "probándose"
                        "kept" -> "se queda"
                        "reverted" -> "deshecho"
                        else -> "espera confirmarse"
                    }
                    Text("• ${c.optString("label")}: ${c.optString("from")} → ${c.optString("to")} ($state)", style = MaterialTheme.typography.bodySmall)
                    Text("  «${c.optString("reason")}»", style = MaterialTheme.typography.labelSmall, color = muted)
                }
            }
        }
    }
}
