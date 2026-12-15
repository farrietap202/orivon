package com.orivon.remote

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import com.orivon.remote.data.AndroidUpdateStatus
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.launch
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val client = OrivonClient(applicationContext)
        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Color(0xFF06B6D4),
                    secondary = Color(0xFF6366F1),
                    background = Color(0xFF0B0F17),
                    surface = Color(0xFF131A26),
                )
            ) {
                OrivonRemoteApp(client)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OrivonRemoteApp(client: OrivonClient) {
    var tab by remember { mutableIntStateOf(0) }
    var statusMsg by remember { mutableStateOf("Orivon CEO v${client.appVersion} — Ready") }
    var dashboard by remember { mutableStateOf<JSONObject?>(null) }
    var projects by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var approvals by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var agents by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var hardware by remember { mutableStateOf<JSONObject?>(null) }
    var claude by remember { mutableStateOf<JSONObject?>(null) }
    var geminiImg by remember { mutableStateOf<JSONObject?>(null) }
    var calendar by remember { mutableStateOf<JSONObject?>(null) }
    var updateDialogOpen by remember { mutableStateOf(false) }
    var updateStatus by remember { mutableStateOf<AndroidUpdateStatus?>(null) }
    var updateBusy by remember { mutableStateOf(false) }
    var dialogRepo by remember { mutableStateOf(client.loadPairing().updateRepo) }
    var dialogGhToken by remember { mutableStateOf(client.loadPairing().githubToken) }
    val scope = rememberCoroutineScope()

    var qrInput by remember { mutableStateOf("") }
    var reviewNote by remember { mutableStateOf("") }

    fun refresh() {
        scope.launch {
            try {
                dashboard = client.getJson("/api/v1/dashboard")
                val pArr = client.getArray("/api/v1/projects")
                projects = (0 until pArr.length()).map { pArr.getJSONObject(it) }
                val aArr = client.getArray("/api/v1/approvals")
                approvals = (0 until aArr.length()).map { aArr.getJSONObject(it) }
                val agArr = client.getArray("/api/v1/agents")
                agents = (0 until agArr.length()).map { agArr.getJSONObject(it) }
                hardware = client.getJson("/api/v1/hardware")
                claude = client.getJson("/api/v1/claude")
                geminiImg = client.getJson("/api/v1/gemini/images")
                calendar = client.getJson("/api/v1/calendar")
                statusMsg = "Synced with Orivon Core"
            } catch (e: Exception) {
                statusMsg = e.message ?: "Connection failed"
            }
        }
    }

    fun checkUpdatesNow() {
        scope.launch {
            updateBusy = true
            updateDialogOpen = true
            updateStatus = client.checkUpdates()
            updateBusy = false
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Orivon CEO Remote", fontWeight = FontWeight.Bold) },
                actions = {
                    TextButton(onClick = { checkUpdatesNow() }) {
                        Text("Actualizar", color = Color(0xFF22D3EE))
                    }
                    IconButton(onClick = { refresh() }) {
                        Icon(Icons.Default.Refresh, contentDescription = "Sync")
                    }
                }
            )
        },
        bottomBar = {
            NavigationBar {
                val items = listOf(
                    "CEO" to Icons.Default.Home,
                    "Studio" to Icons.Default.PlayArrow,
                    "Approvals" to Icons.Default.CheckCircle,
                    "Agents" to Icons.Default.Person,
                    "Pair" to Icons.Default.Settings,
                )
                items.forEachIndexed { idx, (label, icon) ->
                    NavigationBarItem(
                        selected = tab == idx,
                        onClick = { tab = idx },
                        icon = { Icon(icon, contentDescription = label) },
                        label = { Text(label) }
                    )
                }
            }
        }
    ) { pad ->
        Column(Modifier.padding(pad).padding(16.dp).fillMaxSize()) {
            Text(statusMsg, style = MaterialTheme.typography.labelMedium, color = Color(0xFF22D3EE))
            Spacer(Modifier.height(10.dp))

            when (tab) {
                0 -> {
                    val emergency = dashboard?.optBoolean("emergency_stop", false) ?: false
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(14.dp)) {
                            Text("Brand: ${dashboard?.optString("media_brand", "VektorLab")}", fontWeight = FontWeight.Bold)
                            Text("Agents Active: ${dashboard?.optInt("agents_active", 0)} / ${dashboard?.optInt("agents_total", 37)}")
                            Text("Productions: ${dashboard?.optInt("projects_count", 0)}")
                            Text("Claude Mode: ${claude?.optString("mode", "LocalOnly")}")
                            Text("Hardware Profile: ${hardware?.optString("profile", "Unknown")}")
                            Text("CR Phase: ${calendar?.optJSONObject("cadence")?.optString("operational_phase", "-")}")
                            Spacer(Modifier.height(10.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = if (emergency) Color(0xFF10B981) else Color(0xFFDC2626)
                                    ),
                                    onClick = {
                                        scope.launch {
                                            try {
                                                client.postJson("/api/v1/security/emergency-stop", JSONObject().put("active", !emergency))
                                                refresh()
                                            } catch (e: Exception) {
                                                statusMsg = e.message ?: "Failed"
                                            }
                                        }
                                    }
                                ) {
                                    Text(if (emergency) "Resume Enterprise" else "EMERGENCY STOP")
                                }
                                OutlinedButton(onClick = { checkUpdatesNow() }) {
                                    Text("Actualizar App")
                                }
                            }
                            val gemOn = geminiImg?.optBoolean("enabled", false) ?: false
                            Spacer(Modifier.height(6.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(onClick = {
                                    scope.launch {
                                        try {
                                            val res = client.postJson("/api/v1/autonomy/tick", JSONObject().put("force_production", true))
                                            statusMsg = "Autonomy (${res.optString("llm_provider_used")}): ${res.optString("verdict")}"
                                            refresh()
                                        } catch (e: Exception) {
                                            statusMsg = e.message ?: "Autonomy error"
                                        }
                                    }
                                }) {
                                    Text("Ciclo Autónomo")
                                }
                                OutlinedButton(onClick = {
                                    scope.launch {
                                        try {
                                            val res = client.postJson("/api/v1/gemini/images", JSONObject().put("enabled", !gemOn))
                                            geminiImg = res
                                            statusMsg = "Gemini Images: ${if (res.optBoolean("enabled")) "ON" else "OFF"}"
                                        } catch (e: Exception) {
                                            statusMsg = e.message ?: "Gemini toggle error"
                                        }
                                    }
                                }) {
                                    Text("Gemini Img: ${if (gemOn) "ON" else "OFF"}")
                                }
                            }
                        }
                    }
                }
                1 -> {
                    val ctx = LocalContext.current
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(projects) { p ->
                            val pid = p.optString("id")
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(12.dp)) {
                                    Text(p.optString("title"), fontWeight = FontWeight.Bold)
                                    Text("Status: ${p.optString("status")} • Est: ${p.optDouble("viral_prediction_score")}")
                                    Spacer(Modifier.height(6.dp))
                                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                        OutlinedButton(onClick = {
                                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(client.buildMediaUrl(pid, "video_16_9"))))
                                        }) { Text("16:9") }
                                        OutlinedButton(onClick = {
                                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(client.buildMediaUrl(pid, "video_9_16"))))
                                        }) { Text("9:16") }
                                        OutlinedButton(onClick = {
                                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(client.buildMediaUrl(pid, "audio"))))
                                        }) { Text("Audio") }
                                    }
                                    Spacer(Modifier.height(6.dp))
                                    OutlinedTextField(
                                        value = reviewNote,
                                        onValueChange = { reviewNote = it },
                                        label = { Text("Owner feedback") },
                                        modifier = Modifier.fillMaxWidth()
                                    )
                                    Spacer(Modifier.height(6.dp))
                                    Button(onClick = {
                                        scope.launch {
                                            try {
                                                val body = JSONObject()
                                                    .put("project_id", p.optString("id"))
                                                    .put("overall_score", 9).put("visual_score", 9)
                                                    .put("narrative_score", 9).put("audio_score", 8)
                                                    .put("voice_score", 8).put("pacing_score", 9)
                                                    .put("thumbnail_score", 9).put("originality_score", 9)
                                                    .put("comment", reviewNote.ifBlank { "Approved from Android CEO" })
                                                    .put("is_permanent", true)
                                                client.postJson("/api/v1/reviews/human", body)
                                                statusMsg = "Review submitted"
                                            } catch (e: Exception) {
                                                statusMsg = e.message ?: "Error"
                                            }
                                        }
                                    }) { Text("Submit Rating") }
                                }
                            }
                        }
                    }
                }
                2 -> {
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(approvals) { a ->
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(12.dp)) {
                                    Text(a.optString("title"), fontWeight = FontWeight.Bold)
                                    Text(a.optString("description"))
                                    Text("Status: ${a.optString("status")}")
                                    if (a.optString("status") == "pending") {
                                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            Button(onClick = {
                                                scope.launch {
                                                    try {
                                                        client.postJson("/api/v1/approvals/${a.optString("id")}/resolve", JSONObject().put("approved", true))
                                                        refresh()
                                                    } catch (e: Exception) { statusMsg = e.message ?: "Err" }
                                                }
                                            }) { Text("Approve") }
                                            OutlinedButton(onClick = {
                                                scope.launch {
                                                    try {
                                                        client.postJson("/api/v1/approvals/${a.optString("id")}/resolve", JSONObject().put("approved", false))
                                                        refresh()
                                                    } catch (e: Exception) { statusMsg = e.message ?: "Err" }
                                                }
                                            }) { Text("Reject") }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                3 -> {
                    var tick by remember { mutableIntStateOf(0) }
                    LaunchedEffect(Unit) {
                        while (true) {
                            delay(550L)
                            tick = (tick + 1) % 1000
                        }
                    }
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        item {
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(12.dp)) {
                                    Text("Virtual Office HQ (37 Employees)", fontWeight = FontWeight.Bold)
                                    Text("Ultra-low-power live floor map", style = MaterialTheme.typography.labelSmall, color = Color(0xFF94A3B8))
                                    Spacer(Modifier.height(8.dp))
                                    Canvas(modifier = Modifier.fillMaxWidth().height(150.dp)) {
                                        drawRect(Color(0xFF090D16))
                                        val rw = size.width / 3f - 10f
                                        val rh = size.height / 2f - 10f
                                        val roomColors = listOf(
                                            Color(0xFF06B6D4), Color(0xFF8B5CF6), Color(0xFFEC4899),
                                            Color(0xFFF59E0B), Color(0xFF10B981), Color(0xFF3B82F6)
                                        )
                                        for (r in 0 until 6) {
                                            val col = r % 3
                                            val row = r / 3
                                            val rx = 6f + col * (rw + 7f)
                                            val ry = 6f + row * (rh + 7f)
                                            drawRoundRect(
                                                color = Color(0xFF131A26),
                                                topLeft = Offset(rx, ry),
                                                size = Size(rw, rh),
                                                cornerRadius = CornerRadius(12f, 12f)
                                            )
                                            val count = if (r == 3) 9 else if (r == 5) 8 else 5
                                            for (i in 0 until count) {
                                                val ax = rx + 18f + (i % 4) * ((rw - 28f) / 4f)
                                                val ay = ry + 24f + (i / 4) * 24f + (if ((tick + i) % 5 == 0) -3f else 0f)
                                                drawCircle(roomColors[r], radius = 6f, center = Offset(ax, ay))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        items(agents) { ag ->
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(10.dp)) {
                                    Text("#${ag.optInt("code")} ${ag.optString("name")} (${ag.optString("department")})", fontWeight = FontWeight.SemiBold)
                                    Text("Model: ${ag.optString("assigned_model")} • Status: ${ag.optString("status")}")
                                }
                            }
                        }
                    }
                }
                4 -> {
                    val current = client.loadPairing()
                    var endpoint by remember { mutableStateOf(current.endpoint) }
                    var token by remember { mutableStateOf(current.token) }
                    var readOnly by remember { mutableStateOf(current.readOnly) }
                    var updateRepo by remember { mutableStateOf(current.updateRepo) }
                    var githubToken by remember { mutableStateOf(current.githubToken) }

                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        item {
                            OutlinedTextField(value = qrInput, onValueChange = { qrInput = it }, label = { Text("Paste QR Pairing JSON") }, modifier = Modifier.fillMaxWidth())
                            Spacer(Modifier.height(6.dp))
                            Button(onClick = {
                                try {
                                    val applied = client.applyQrJson(qrInput)
                                    endpoint = applied.endpoint; token = applied.token; readOnly = applied.readOnly; updateRepo = applied.updateRepo
                                    statusMsg = "QR pairing saved"
                                    refresh()
                                } catch (e: Exception) { statusMsg = e.message ?: "Invalid QR JSON" }
                            }) { Text("Apply QR Pairing") }

                            HorizontalDivider(Modifier.padding(vertical = 8.dp))
                            OutlinedTextField(value = endpoint, onValueChange = { endpoint = it }, label = { Text("Desktop / Tunnel Endpoint") }, modifier = Modifier.fillMaxWidth())
                            if (endpoint.startsWith("https://")) {
                                Text("Encrypted Cloudflare Tunnel / HTTPS active", color = Color(0xFF10B981), style = MaterialTheme.typography.labelSmall)
                            }
                            OutlinedTextField(value = token, onValueChange = { token = it }, label = { Text("Device Session Token") }, modifier = Modifier.fillMaxWidth())
                            OutlinedTextField(value = updateRepo, onValueChange = { updateRepo = it }, label = { Text("Update GitHub Repo (owner/repo)") }, modifier = Modifier.fillMaxWidth())
                            OutlinedTextField(value = githubToken, onValueChange = { githubToken = it }, label = { Text("GitHub Token (private repo updates)") }, modifier = Modifier.fillMaxWidth())
                            Row {
                                Checkbox(checked = readOnly, onCheckedChange = { readOnly = it })
                                Text("Read-Only Supervision Mode", modifier = Modifier.padding(top = 12.dp))
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = {
                                    client.savePairing(endpoint, token, readOnly, updateRepo, githubToken)
                                    statusMsg = "Saved pairing & update settings"
                                    refresh()
                                }) { Text("Save & Connect") }
                                OutlinedButton(onClick = {
                                    client.savePairing(endpoint, token, readOnly, updateRepo, githubToken)
                                    checkUpdatesNow()
                                }) { Text("Buscar Actualizaciones") }
                            }
                        }
                    }
                }
            }
        }
    }

    if (updateDialogOpen) {
        AlertDialog(
            onDismissRequest = { updateDialogOpen = false },
            title = { Text("Actualizaciones Orivon (v${client.appVersion})") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = dialogRepo,
                        onValueChange = { dialogRepo = it },
                        label = { Text("Repo GitHub (owner/repo)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                    OutlinedTextField(
                        value = dialogGhToken,
                        onValueChange = { dialogGhToken = it },
                        label = { Text("GitHub Token (repo privado)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                    if (updateBusy) {
                        LinearProgressIndicator(Modifier.fillMaxWidth())
                        Text("Consultando GitHub Releases...")
                    } else if (updateStatus != null) {
                        val st = updateStatus!!
                        if (st.error != null) {
                            Text(st.error, color = Color(0xFFEF4444), style = MaterialTheme.typography.bodySmall)
                        } else if (st.updateAvailable) {
                            Text("Nueva versión disponible: v${st.latestVersion}", fontWeight = FontWeight.Bold, color = Color(0xFF10B981))
                            Text("Archivo: ${st.assetName ?: "APK"}")
                            if (st.notes.isNotBlank()) Text(st.notes, style = MaterialTheme.typography.bodySmall)
                        } else {
                            Text("Estás al día (v${st.currentVersion}).")
                        }
                    }
                }
            },
            confirmButton = {
                val st = updateStatus
                if (st != null && st.updateAvailable && st.downloadUrl != null) {
                    Button(onClick = {
                        scope.launch {
                            updateBusy = true
                            try {
                                client.saveUpdateConfig(dialogRepo, dialogGhToken)
                                statusMsg = client.downloadAndTriggerApkInstall(st.downloadUrl, st.assetName ?: "orivon-update.apk")
                                updateDialogOpen = false
                            } catch (e: Exception) {
                                statusMsg = e.message ?: "APK install error"
                            } finally {
                                updateBusy = false
                            }
                        }
                    }) { Text("Descargar e Instalar") }
                } else {
                    Button(onClick = {
                        client.saveUpdateConfig(dialogRepo, dialogGhToken)
                        checkUpdatesNow()
                    }) { Text("Buscar") }
                }
            },
            dismissButton = {
                TextButton(onClick = { updateDialogOpen = false }) { Text("Cerrar") }
            }
        )
    }
}
