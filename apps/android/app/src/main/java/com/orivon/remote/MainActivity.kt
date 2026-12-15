package com.orivon.remote

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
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
    var statusMsg by remember { mutableStateOf("Ready to connect via QR pairing") }
    var dashboard by remember { mutableStateOf<JSONObject?>(null) }
    var projects by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var approvals by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var agents by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var hardware by remember { mutableStateOf<JSONObject?>(null) }
    var claude by remember { mutableStateOf<JSONObject?>(null) }
    var calendar by remember { mutableStateOf<JSONObject?>(null) }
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
                calendar = client.getJson("/api/v1/calendar")
                statusMsg = "Synced with Orivon Core"
            } catch (e: Exception) {
                statusMsg = e.message ?: "Connection failed"
            }
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Orivon CEO Remote", fontWeight = FontWeight.Bold) },
                actions = {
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
                                Text(if (emergency) "Resume Enterprise" else "GLOBAL EMERGENCY STOP")
                            }
                        }
                    }
                }
                1 -> {
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(projects) { p ->
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(12.dp)) {
                                    Text(p.optString("title"), fontWeight = FontWeight.Bold)
                                    Text("Status: ${p.optString("status")} • Est: ${p.optDouble("viral_prediction_score")}")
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
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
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

                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(value = qrInput, onValueChange = { qrInput = it }, label = { Text("Paste QR Pairing JSON") }, modifier = Modifier.fillMaxWidth())
                        Button(onClick = {
                            try {
                                val applied = client.applyQrJson(qrInput)
                                endpoint = applied.endpoint; token = applied.token; readOnly = applied.readOnly
                                statusMsg = "QR pairing saved"
                                refresh()
                            } catch (e: Exception) { statusMsg = e.message ?: "Invalid QR JSON" }
                        }) { Text("Apply QR Pairing") }

                        HorizontalDivider()
                        OutlinedTextField(value = endpoint, onValueChange = { endpoint = it }, label = { Text("Desktop Endpoint") }, modifier = Modifier.fillMaxWidth())
                        OutlinedTextField(value = token, onValueChange = { token = it }, label = { Text("Device Session Token") }, modifier = Modifier.fillMaxWidth())
                        Row {
                            Checkbox(checked = readOnly, onCheckedChange = { readOnly = it })
                            Text("Read-Only Supervision Mode", modifier = Modifier.padding(top = 12.dp))
                        }
                        Button(onClick = {
                            client.savePairing(endpoint, token, readOnly)
                            statusMsg = "Saved pairing settings"
                            refresh()
                        }) { Text("Save & Connect") }
                    }
                }
            }
        }
    }
}
